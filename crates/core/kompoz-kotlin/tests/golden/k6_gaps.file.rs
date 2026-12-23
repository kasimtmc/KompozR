::kompoz::__kompoz_feature_material3!("Button");
::kompoz::__kompoz_feature_test!("createKompozRule");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzCart {
    #[doc(hidden)]
    pub __kz_super: ::kompoz::runtime::kt::KtVal<ViewModelImpl>,
    _items: ::kompoz::runtime::kt::KtVal<MutableStateFlow<::std::vec::Vec<::std::string::String>>>,
    items: ::kompoz::runtime::kt::KtVal<StateFlow<::std::vec::Vec<::std::string::String>>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Cart {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzCart>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Cart() -> Cart {
    Cart::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Cart {
    #[doc(hidden)]
    pub fn __kz_new() -> Cart {
        ::kompoz::runtime::kt::kt_class_named::<Cart>(
            ::core::option::Option::Some("Cart"),
            ::core::option::Option::Some("Cart"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Cart>(::core::option::Option::None);
        let __kz_this = Cart {
            __kz_this: ::std::rc::Rc::new(__KzCart {
                __kz_super: ::kompoz::runtime::kt::KtVal::new(),
                _items: ::kompoz::runtime::kt::KtVal::new(),
                items: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    pub fn __kz_new_default() -> Cart {
        Cart::__kz_new()
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.__kz_super.init(ViewModelImpl::new());
        ::kompoz::runtime::named_args!({
            self.__kz_this._items.init(MutableStateFlow::new(::core::convert::identity::<
                ::std::vec::Vec<::std::string::String>,
            >(::kompoz::runtime::kt::list_of([]))));
            self.__kz_this.items.init(self._items().as_state_flow());
        })
    }
    fn _items(&self) -> MutableStateFlow<::std::vec::Vec<::std::string::String>> {
        self.__kz_this._items.get()
    }
    pub fn items(&self) -> StateFlow<::std::vec::Vec<::std::string::String>> {
        self.__kz_this.items.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Cart {
    pub fn add(&self, item: impl ::core::convert::Into<::std::string::String>) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let item: ::std::string::String = ::core::convert::Into::into(item);
        ::kompoz::runtime::named_args!({
            self._items().update(|it| {
                let it = ::core::clone::Clone::clone(it);
                ::kompoz::runtime::kt::KtList::plus_element(&it, item.clone())
            });
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Cart {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Cart {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Cart {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Cart {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Cart {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Cart",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Cart {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Cart {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ViewModel for Cart {
    fn view_model_impl(&self) -> &ViewModelImpl {
        (&self.__kz_this.__kz_super).get_ref()
    }
    fn new_instance(extras: &CreationExtras) -> ::core::option::Option<Self> {
        let _ = extras;
        ::core::option::Option::Some(Cart::__kz_new_default())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ViewModelRef for Cart {
    type Model = Cart;
    fn from_rc(model: ::std::rc::Rc<Cart>) -> Cart {
        ::core::clone::Clone::clone(&*model)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn cart_items() -> ::kompoz::runtime::kt::ListView<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Cart()), {
        let cart = Cart();
        cart.add("apple");
        cart.add("pear");
        return ::kompoz::runtime::kt::ListView::from(cart.items().value());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub struct Task {
    pub title: ::std::string::String,
    pub done: bool,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Task(title: impl ::core::convert::Into<::std::string::String>, #[default(false)] done: bool) -> Task {
    let title: ::std::string::String = ::core::convert::Into::into(title);
    Task::__kz_new(title, done)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Task {
    #[doc(hidden)]
    pub fn __kz_new(title: ::std::string::String, done: bool) -> Task {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Task>(
            ::core::option::Option::Some("Task"),
            ::core::option::Option::Some("Task"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Task>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Task(rd)), { Task { title, done } })
    }
    pub fn title(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.title)
    }
    pub fn done(&self) -> bool {
        self.done
    }
    pub fn component1(&self) -> ::std::string::String {
        self.title()
    }
    pub fn component2(&self) -> bool {
        self.done()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Task {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . title))] title: ::std::string::String,
        # [default (self . done)] done: bool,
    ) -> Task {
        Task::__kz_new(title, done)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Task {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.title, state);
        ::core::hash::Hash::hash(&self.done, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Task {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Task {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Task {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Task(");
        __kz_out.push_str("title=");
        (&::kompoz::runtime::kt::KtProbe(&self.title)).kt_write_probe(__kz_out);
        __kz_out.push_str(", done=");
        (&::kompoz::runtime::kt::KtProbe(&self.done)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Task {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Task {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait FilterOpenMembers: ::kompoz::runtime::kt::KtObject {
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
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub enum Filter {
    All(FilterAll),
    Open(FilterOpen),
    Search(FilterSearch),
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<FilterAll> for Filter {
    fn from(value: FilterAll) -> Filter {
        Filter::All(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<FilterAll> for Filter {
    fn kt_as_safe(&self) -> ::core::option::Option<FilterAll> {
        match self {
            Filter::All(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<FilterAll> for Filter {
    fn eq(&self, other: &FilterAll) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Filter::All(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Filter> for FilterAll {
    fn eq(&self, other: &Filter) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<FilterOpen> for Filter {
    fn from(value: FilterOpen) -> Filter {
        Filter::Open(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<FilterOpen> for Filter {
    fn kt_as_safe(&self) -> ::core::option::Option<FilterOpen> {
        match self {
            Filter::Open(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<FilterOpen> for Filter {
    fn eq(&self, other: &FilterOpen) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Filter::Open(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Filter> for FilterOpen {
    fn eq(&self, other: &Filter) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<FilterSearch> for Filter {
    fn from(value: FilterSearch) -> Filter {
        Filter::Search(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<FilterSearch> for Filter {
    fn kt_as_safe(&self) -> ::core::option::Option<FilterSearch> {
        match self {
            Filter::Search(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<FilterSearch> for Filter {
    fn eq(&self, other: &FilterSearch) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Filter::Search(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Filter> for FilterSearch {
    fn eq(&self, other: &Filter) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Filter {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        match self {
            Filter::All(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
            Filter::Open(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
            Filter::Search(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Filter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Filter {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterOpenMembers for Filter {
    fn label(&self) -> ::std::string::String {
        match self {
            Filter::All(v) => FilterOpenMembers::label(v),
            Filter::Open(v) => FilterOpenMembers::label(v),
            Filter::Search(v) => FilterOpenMembers::label(v),
        }
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self)
            || match self {
                Filter::All(v) => FilterOpenMembers::__kz_eq(v, other),
                Filter::Open(v) => FilterOpenMembers::__kz_eq(v, other),
                Filter::Search(v) => FilterOpenMembers::__kz_eq(v, other),
            }
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = &to;
        match self {
            Filter::All(v) => FilterOpenMembers::__kz_cast(v, to),
            Filter::Open(v) => FilterOpenMembers::__kz_cast(v, to),
            Filter::Search(v) => FilterOpenMembers::__kz_cast(v, to),
        }
    }
    fn __kz_hash_code(&self) -> i32 {
        match self {
            Filter::All(v) => FilterOpenMembers::__kz_hash_code(v),
            Filter::Open(v) => FilterOpenMembers::__kz_hash_code(v),
            Filter::Search(v) => FilterOpenMembers::__kz_hash_code(v),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzFilterAll {
    label: ::kompoz::runtime::kt::KtVal<::std::string::String>,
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
pub struct FilterAll {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for FilterAll {
    fn default() -> Self {
        FilterAll::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterAll {
    #[doc(hidden)]
    pub fn __kz_object() -> FilterAll {
        let _ = Self::__kz_state();
        FilterAll {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzFilterAll {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzFilterAll > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(|| __KzFilterAll { label: ::kompoz::runtime::kt::KtVal::new() }, |_| FilterAll {}.__kz_init())
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<FilterAll>(
            ::core::option::Option::Some("All"),
            ::core::option::Option::Some("Filter.All"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<FilterAll>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<FilterAll>(), |__kz_o| {
                FilterOpenMembers::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<FilterAll>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<FilterAll>().is_some_and(|__kz_a| FilterOpenMembers::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!({
            Self::__kz_state().label.init(::std::string::String::from("all"));
        })
    }
    pub fn label(&self) -> ::std::string::String {
        Self::__kz_state().label.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl FilterAll {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for FilterAll {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzFilterAll as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for FilterAll {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Filter.All",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for FilterAll {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for FilterAll {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterOpenMembers for FilterAll {
    fn label(&self) -> ::std::string::String {
        FilterAll::label(self)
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
        if to == ::core::any::TypeId::of::<Filter>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(
                <Filter as ::core::convert::From<Self>>::from(::core::clone::Clone::clone(self)),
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
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzFilterOpen {
    label: ::kompoz::runtime::kt::KtVal<::std::string::String>,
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
pub struct FilterOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for FilterOpen {
    fn default() -> Self {
        FilterOpen::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterOpen {
    #[doc(hidden)]
    pub fn __kz_object() -> FilterOpen {
        let _ = Self::__kz_state();
        FilterOpen {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzFilterOpen {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzFilterOpen > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| {
            s.get(|| __KzFilterOpen { label: ::kompoz::runtime::kt::KtVal::new() }, |_| FilterOpen {}.__kz_init())
        })
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<FilterOpen>(
            ::core::option::Option::Some("Open"),
            ::core::option::Option::Some("Filter.Open"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<FilterOpen>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<FilterOpen>(), |__kz_o| {
                FilterOpenMembers::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<FilterOpen>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<FilterOpen>().is_some_and(|__kz_a| FilterOpenMembers::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!({
            Self::__kz_state().label.init(::std::string::String::from("open"));
        })
    }
    pub fn label(&self) -> ::std::string::String {
        Self::__kz_state().label.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl FilterOpen {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for FilterOpen {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzFilterOpen as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for FilterOpen {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Filter.Open",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for FilterOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for FilterOpen {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterOpenMembers for FilterOpen {
    fn label(&self) -> ::std::string::String {
        FilterOpen::label(self)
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
        if to == ::core::any::TypeId::of::<Filter>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(
                <Filter as ::core::convert::From<Self>>::from(::core::clone::Clone::clone(self)),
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
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct FilterSearch {
    pub text: ::std::string::String,
    pub label: ::std::string::String,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn FilterSearch(text: impl ::core::convert::Into<::std::string::String>) -> FilterSearch {
    let text: ::std::string::String = ::core::convert::Into::into(text);
    FilterSearch::__kz_new(text)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterSearch {
    #[doc(hidden)]
    pub fn __kz_new(text: ::std::string::String) -> FilterSearch {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<FilterSearch>(
            ::core::option::Option::Some("Search"),
            ::core::option::Option::Some("Filter.Search"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<FilterSearch>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<FilterSearch>(), |__kz_o| {
                FilterOpenMembers::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<FilterSearch>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<FilterSearch>().is_some_and(|__kz_a| FilterOpenMembers::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!(types(FilterSearch(r)), {
            let label: ::std::string::String = ::kompoz::runtime::kt::template!("search ", text);
            FilterSearch { text, label }
        })
    }
    pub fn text(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.text)
    }
    pub fn label(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.label)
    }
    pub fn component1(&self) -> ::std::string::String {
        self.text()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl FilterSearch {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . text))] text: ::std::string::String,
    ) -> FilterSearch {
        FilterSearch::__kz_new(text)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for FilterSearch {
    fn eq(&self, other: &Self) -> bool {
        true && self.text == other.text
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for FilterSearch {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.text, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for FilterSearch {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for FilterSearch {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for FilterSearch {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Search(");
        __kz_out.push_str("text=");
        (&::kompoz::runtime::kt::KtProbe(&self.text)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for FilterSearch {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for FilterSearch {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl FilterOpenMembers for FilterSearch {
    fn label(&self) -> ::std::string::String {
        FilterSearch::label(self)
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
        if to == ::core::any::TypeId::of::<Filter>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(
                <Filter as ::core::convert::From<Self>>::from(::core::clone::Clone::clone(self)),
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
# [:: kompoz :: runtime :: named (pub trait ListVisibleExt)]
impl ::std::vec::Vec<Task> {
    fn visible(self, filter: Filter) -> ::std::vec::Vec<Task> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                let __kz_w1 = filter.clone();
                match &__kz_w1 {
                    Filter::All(_) => self.clone(),
                    Filter::Open(_) => ::kompoz::runtime::kt::KtList::filter(&self, |it| !it.done()),
                    Filter::Search(__kz_case4) => {
                        #[allow(unused_variables)]
                        let filter = ::core::clone::Clone::clone(__kz_case4);
                        {
                            ::kompoz::runtime::kt::KtList::filter(&self, |it| {
                                ::kompoz::runtime::kt::KtStr::contains(&it.title(), filter.text(), true)
                            })
                        }
                    }
                }
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn filter_of(which: i32) -> Filter {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(FilterSearch(r)), {
        {
            let __kz_w5 = which;
            if __kz_w5 == 0 {
                ::core::convert::Into::<Filter>::into(FilterAll::__kz_object())
            } else if __kz_w5 == 1 {
                ::core::convert::Into::<Filter>::into(FilterOpen::__kz_object())
            } else {
                ::core::convert::Into::<Filter>::into(FilterSearch("guide"))
            }
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn visible_titles(which: i32) -> ::std::vec::Vec<::std::string::String> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Task(rd)), {
        let mut tasks = ::kompoz::runtime::kt::list_of([
            Task("Write the guide", done = true),
            Task("Translate it"),
            Task("Check the guide"),
        ]);
        return ::kompoz::runtime::kt::KtList::map(&tasks.clone().visible(filter_of(which)), |it| it.title());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn describe(f: Filter) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ f.label() })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn when_typed(which: i32) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(FilterSearch(r)), {
        let declared: Filter = {
            let __kz_w6 = which;
            if __kz_w6 == 0 {
                ::core::convert::Into::<Filter>::into(FilterAll::__kz_object())
            } else if __kz_w6 == 1 {
                ::core::convert::Into::<Filter>::into(FilterOpen::__kz_object())
            } else {
                ::core::convert::Into::<Filter>::into(FilterSearch("a"))
            }
        };
        let inferred = {
            let __kz_w7 = which;
            if __kz_w7 == 0 {
                ::core::convert::Into::<Filter>::into(FilterAll::__kz_object())
            } else {
                ::core::convert::Into::<Filter>::into(FilterSearch("b"))
            }
        };
        let ifed = if which == 0 {
            ::core::convert::Into::<Filter>::into(FilterOpen::__kz_object())
        } else {
            ::core::convert::Into::<Filter>::into(FilterAll::__kz_object())
        };
        let mut assigned: Filter = ::core::convert::Into::<Filter>::into(FilterAll::__kz_object());
        let before = describe(assigned.clone());
        assigned = {
            let __kz_w8 = which;
            if __kz_w8 == 0 {
                ::core::convert::Into::<Filter>::into(FilterOpen::__kz_object())
            } else {
                ::core::convert::Into::<Filter>::into(FilterSearch("c"))
            }
        };
        let given = describe({
            let __kz_w9 = which;
            if __kz_w9 == 0 {
                ::core::convert::Into::<Filter>::into(FilterAll::__kz_object())
            } else {
                ::core::convert::Into::<Filter>::into(FilterOpen::__kz_object())
            }
        });
        return ::kompoz::runtime::kt::KtList::join_to_string(
            &::kompoz::runtime::kt::list_of([
                describe(declared.clone()),
                describe(inferred.clone()),
                describe(ifed.clone()),
                before.clone(),
                describe(assigned.clone()),
                given.clone(),
            ]),
            ", ",
            "",
            "",
            -1,
            "...",
            ::core::option::Option::None,
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Likes() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let likes = ::kompoz::runtime::key(&(84u32, 18u32), || remember(|| ::kompoz::runtime::mutable_state_of!(0)));
    ::kompoz::runtime::key(&(85u32, 5u32), || {
        Button(
            || {
                ::kompoz::runtime::kt::post_inc(&likes);
            },
            || {
                ::kompoz::runtime::key(&(85u32, 37u32), || {
                    Text(::kompoz::runtime::kt::template!(
                        "Likes: ",
                        ::kompoz::runtime::kt::KtDelegate::get_value(&likes)
                    ))
                });
            },
        )
    });
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn likes_are_counted() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let rule = ::kompoz::test::create_kompoz_rule();
        rule.set_content(::kompoz::runtime::kompozable_lambda!(move || {
            Likes();
        }));
        rule.on_node_with_text("Likes: 0").assert_exists();
        rule.on_node_with_text("Likes: 0").perform_click();
        rule.on_node_with_text("Likes: 1").assert_exists();
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn likes_by_reference() -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let rule = ::kompoz::test::create_kompoz_rule();
        rule.set_content(::kompoz::runtime::kompozable_lambda!(move || { Likes() }));
        rule.on_node_with_text("Likes: 0").perform_click();
        rule.on_node_with_text("Likes: 1").perform_click();
        return ::kompoz::runtime::kt::KtList::size(&rule.on_all_nodes_with_text("Likes: 2").fetch_semantics_nodes())
            == 1;
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait Source<T>: ::kompoz::runtime::kt::KtObject {
    fn get(&self) -> T;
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for dyn Source<T> {
    fn eq(&self, other: &Self) -> bool {
        Source::<T>::__kz_eq(self, Source::<T>::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for dyn Source<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for dyn Source<T> {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(Source::<T>::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for dyn Source<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        Source::<T>::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for dyn Source<T> {
    fn kt_hash_code(&self) -> i32 {
        Source::<T>::__kz_hash_code(self)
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
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(Source::<T>::__kz_object(self), || {
            Source::<T>::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn source_of<T: ::core::clone::Clone + 'static>(value: T) -> ::std::rc::Rc<dyn Source<T>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            #[allow(non_camel_case_types)]
            struct __KzObject<T, F0> {
                m0: F0,
                __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
            }
            impl<T: ::core::clone::Clone + 'static, F0: ::core::ops::Fn() -> T + 'static> Source<T> for __KzObject<T, F0> {
                fn get(&self) -> T {
                    (self.m0)()
                }
            }
            impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                fn eq(&self, other: &Self) -> bool {
                    ::core::ptr::eq(self, other)
                }
            }
            impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    ::core::write!(f, "<object>@{:p}", self)
                }
            }
            let __kz_object10: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(__KzObject {
                m0: {
                    let value = ::core::clone::Clone::clone(&value);
                    move || -> T {
                        #[allow(unused_imports)]
                        use ::kompoz::runtime::kt::ext::*;
                        let _ = ();
                        ::kompoz::runtime::named_args!({ value.clone() })
                    }
                },
                __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
            });
            __kz_object10
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn counting<T: ::core::clone::Clone + 'static>(value: T) -> ::std::rc::Rc<dyn Source<T>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            let reads = ::kompoz::runtime::kt::Ref::new(0);
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<T, F0> {
                    m0: F0,
                    __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
                }
                impl<T: ::core::clone::Clone + 'static, F0: ::core::ops::Fn() -> T + 'static> Source<T> for __KzObject<T, F0> {
                    fn get(&self) -> T {
                        (self.m0)()
                    }
                }
                impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                    fn eq(&self, other: &Self) -> bool {
                        ::core::ptr::eq(self, other)
                    }
                }
                impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        ::core::write!(f, "<object>@{:p}", self)
                    }
                }
                let __kz_object11: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let reads = ::core::clone::Clone::clone(&reads);
                        let value = ::core::clone::Clone::clone(&value);
                        move || -> T {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({
                                ::kompoz::runtime::kt::post_inc(&reads);
                                return value.clone();
                            })
                        }
                    },
                    __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
                });
                __kz_object11
            }
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn helped<T: ::core::clone::Clone + 'static>(value: T) -> ::std::rc::Rc<dyn Source<T>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        {
            let twice: ::std::rc::Rc<dyn ::core::ops::Fn() -> ::std::vec::Vec<T>> = ::std::rc::Rc::new({
                let value = ::kompoz::runtime::__private::capture(&value);
                move || -> ::std::vec::Vec<T> {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::list_of([value.clone(), value.clone()]) })
                }
            });
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<T, F0> {
                    m0: F0,
                    __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
                }
                impl<T: ::core::clone::Clone + 'static, F0: ::core::ops::Fn() -> T + 'static> Source<T> for __KzObject<T, F0> {
                    fn get(&self) -> T {
                        (self.m0)()
                    }
                }
                impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                    fn eq(&self, other: &Self) -> bool {
                        ::core::ptr::eq(self, other)
                    }
                }
                impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        ::core::write!(f, "<object>@{:p}", self)
                    }
                }
                let __kz_object12: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let twice = ::core::clone::Clone::clone(&twice);
                        move || -> T {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtList::first(&twice()) })
                        }
                    },
                    __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
                });
                __kz_object12
            }
        }
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn unrelated<T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString>(
    value: T,
) -> ::std::rc::Rc<dyn Source<::std::string::String>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::println(value.clone());
        return {
            #[allow(non_camel_case_types)]
            struct __KzObject<T, F0> {
                m0: F0,
                __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
            }
            impl<
                T: ::core::clone::Clone + 'static + ::kompoz::runtime::kt::KtToString,
                F0: ::core::ops::Fn() -> ::std::string::String + 'static,
            > Source<::std::string::String> for __KzObject<T, F0>
            {
                fn get(&self) -> ::std::string::String {
                    (self.m0)()
                }
            }
            impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                fn eq(&self, other: &Self) -> bool {
                    ::core::ptr::eq(self, other)
                }
            }
            impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    ::core::write!(f, "<object>@{:p}", self)
                }
            }
            let __kz_object13: ::std::rc::Rc<dyn Source<::std::string::String>> = ::std::rc::Rc::new(__KzObject {
                m0: {
                    move || -> ::std::string::String {
                        #[allow(unused_imports)]
                        use ::kompoz::runtime::kt::ext::*;
                        let _ = ();
                        ::kompoz::runtime::named_args!({ ::std::string::String::from("unrelated") })
                    }
                },
                __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
            });
            __kz_object13
        };
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn local_holder<T: ::core::clone::Clone + 'static>(value: T) -> ::std::rc::Rc<dyn Source<T>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(LocalHolderHolder()), {
        return {
            let __kz_shared14: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new({
                let __kz_made: LocalHolderHolder<T> = {
                    let __kz_capturing0 = ::kompoz::runtime::kt::capturing(__KzEnvLocalHolderHolder::<T> {
                        cap_value: value.clone(),
                        __kz_types: ::core::marker::PhantomData,
                    });
                    LocalHolderHolder()
                };
                __kz_made
            });
            __kz_shared14
        };
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzLocalHolderHolder<T> {
    #[doc(hidden)]
    pub __kz_env: __KzEnvLocalHolderHolder<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct LocalHolderHolder<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzLocalHolderHolder<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn LocalHolderHolder<T: ::core::clone::Clone + 'static>() -> LocalHolderHolder<T> {
    LocalHolderHolder::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> LocalHolderHolder<T> {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> LocalHolderHolder<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Holder"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                Source::<T>::__kz_cast(__kz_o, __kz_to)
            })
        });
        let __kz_this = LocalHolderHolder {
            __kz_this: ::std::rc::Rc::new(__KzLocalHolderHolder {
                __kz_env: ::kompoz::runtime::kt::captured::<__KzEnvLocalHolderHolder<T>>(),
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
        #[allow(unused_variables)]
        let __kz_cap_value = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_value);
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> LocalHolderHolder<T> {
    pub fn get(&self) -> T {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        #[allow(unused_variables)]
        let __kz_cap_value = ::core::clone::Clone::clone(&self.__kz_this.__kz_env.cap_value);
        ::kompoz::runtime::named_args!({ __kz_cap_value.clone() })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for LocalHolderHolder<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for LocalHolderHolder<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for LocalHolderHolder<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for LocalHolderHolder<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for LocalHolderHolder<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Holder",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for LocalHolderHolder<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for LocalHolderHolder<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Source<T> for LocalHolderHolder<T> {
    fn get(&self) -> T {
        LocalHolderHolder::get(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Source<T>>>() {
            let o: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<LocalHolderHolder<T>> for ::std::rc::Rc<dyn Source<T>> {
    fn eq(&self, other: &LocalHolderHolder<T>) -> bool {
        Source::<T>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq<::std::rc::Rc<dyn Source<T>>> for LocalHolderHolder<T> {
    fn eq(&self, other: &::std::rc::Rc<dyn Source<T>>) -> bool {
        Source::<T>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Source<T>>>
    for LocalHolderHolder<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Source<T>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
#[derive(:: core :: clone :: Clone)]
pub struct __KzEnvLocalHolderHolder<T> {
    pub cap_value: T,
    pub __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn larger<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd>(a: T, b: T) -> ::std::rc::Rc<dyn Source<T>> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(LargerPick(rr)), {
        let pick: LargerPick<T> = {
            let __kz_made: LargerPick<T> = LargerPick(a.clone(), b.clone());
            __kz_made
        };
        return {
            let __kz_shared15: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(pick.clone());
            __kz_shared15
        };
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzLargerPick<T> {
    x: ::kompoz::runtime::kt::KtVal<T>,
    y: ::kompoz::runtime::kt::KtVal<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct LargerPick<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzLargerPick<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn LargerPick<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd>(x: T, y: T) -> LargerPick<T> {
    LargerPick::__kz_new(x, y)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> LargerPick<T> {
    #[doc(hidden)]
    pub(crate) fn __kz_new(x: T, y: T) -> LargerPick<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Pick"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_casts::<Self>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Self>(), |__kz_o| {
                Source::<T>::__kz_cast(__kz_o, __kz_to)
            })
        });
        let __kz_this = LargerPick {
            __kz_this: ::std::rc::Rc::new(__KzLargerPick {
                x: ::kompoz::runtime::kt::KtVal::new(),
                y: ::kompoz::runtime::kt::KtVal::new(),
            }),
        };
        __kz_this.__kz_init(x, y);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, x: T, y: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.x.init(::core::clone::Clone::clone(&x));
        self.__kz_this.y.init(::core::clone::Clone::clone(&y));
        ::kompoz::runtime::named_args!({})
    }
    pub fn x(&self) -> T {
        self.__kz_this.x.get()
    }
    pub fn y(&self) -> T {
        self.__kz_this.y.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> LargerPick<T> {
    pub fn get(&self) -> T {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ if self.x() > self.y() { self.x() } else { self.y() } })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::cmp::PartialEq for LargerPick<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::cmp::Eq for LargerPick<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::hash::Hash for LargerPick<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::kompoz::runtime::kt::KtHashCode for LargerPick<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::kompoz::runtime::kt::KtToString for LargerPick<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Pick",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::fmt::Display for LargerPick<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::fmt::Debug for LargerPick<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> Source<T> for LargerPick<T> {
    fn get(&self) -> T {
        LargerPick::get(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn Source<T>>>() {
            let o: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::cmp::PartialEq<LargerPick<T>>
    for ::std::rc::Rc<dyn Source<T>>
{
    fn eq(&self, other: &LargerPick<T>) -> bool {
        Source::<T>::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd> ::core::cmp::PartialEq<::std::rc::Rc<dyn Source<T>>>
    for LargerPick<T>
{
    fn eq(&self, other: &::std::rc::Rc<dyn Source<T>>) -> bool {
        Source::<T>::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static + ::core::cmp::PartialOrd>
    ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn Source<T>>> for LargerPick<T>
{
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn Source<T>>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzShelf<T> {
    item: ::kompoz::runtime::kt::KtVal<T>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Shelf<T> {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzShelf<T>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Shelf<T: ::core::clone::Clone + 'static>(item: T) -> Shelf<T> {
    Shelf::__kz_new(item)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> Shelf<T> {
    #[doc(hidden)]
    pub fn __kz_new(item: T) -> Shelf<T> {
        ::kompoz::runtime::kt::kt_class_named::<Self>(
            ::core::option::Option::Some("Shelf"),
            ::core::option::Option::Some("Shelf"),
        );
        let __kz_this =
            Shelf { __kz_this: ::std::rc::Rc::new(__KzShelf { item: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(item);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, item: T) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.item.init(::core::clone::Clone::clone(&item));
        ::kompoz::runtime::named_args!({})
    }
    pub fn item(&self) -> T {
        self.__kz_this.item.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl<T: ::core::clone::Clone + 'static> Shelf<T> {
    pub fn boxed(&self) -> ::std::rc::Rc<dyn Source<T>> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<T, F0> {
                    m0: F0,
                    __kz_types: ::core::marker::PhantomData<fn() -> (T,)>,
                }
                impl<T: ::core::clone::Clone + 'static, F0: ::core::ops::Fn() -> T + 'static> Source<T> for __KzObject<T, F0> {
                    fn get(&self) -> T {
                        (self.m0)()
                    }
                }
                impl<T, F0> ::core::cmp::PartialEq for __KzObject<T, F0> {
                    fn eq(&self, other: &Self) -> bool {
                        ::core::ptr::eq(self, other)
                    }
                }
                impl<T, F0> ::core::fmt::Debug for __KzObject<T, F0> {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        ::core::write!(f, "<object>@{:p}", self)
                    }
                }
                let __kz_object16: ::std::rc::Rc<dyn Source<T>> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let __kz_self = self.clone();
                        move || -> T {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({ __kz_self.item() })
                        }
                    },
                    __kz_types: ::core::marker::PhantomData::<fn() -> (T,)>,
                });
                __kz_object16
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::PartialEq for Shelf<T> {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::cmp::Eq for Shelf<T> {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::hash::Hash for Shelf<T> {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtHashCode for Shelf<T> {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::kompoz::runtime::kt::KtToString for Shelf<T> {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Shelf",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Display for Shelf<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<T: ::core::clone::Clone + 'static> ::core::fmt::Debug for Shelf<T> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzLabelled {
    label: ::kompoz::runtime::kt::KtVal<::std::string::String>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Labelled {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzLabelled>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Labelled(label: impl ::core::convert::Into<::std::string::String>) -> Labelled {
    let label: ::std::string::String = ::core::convert::Into::into(label);
    Labelled::__kz_new(label)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Labelled {
    #[doc(hidden)]
    pub fn __kz_new(label: ::std::string::String) -> Labelled {
        ::kompoz::runtime::kt::kt_class_named::<Labelled>(
            ::core::option::Option::Some("Labelled"),
            ::core::option::Option::Some("Labelled"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Labelled>(::core::option::Option::None);
        let __kz_this =
            Labelled { __kz_this: ::std::rc::Rc::new(__KzLabelled { label: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(label);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, label: ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.label.init(::core::clone::Clone::clone(&label));
        ::kompoz::runtime::named_args!({})
    }
    pub fn label(&self) -> ::std::string::String {
        self.__kz_this.label.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Labelled {
    pub fn source(&self) -> ::std::rc::Rc<dyn Source<::std::string::String>> {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            {
                #[allow(non_camel_case_types)]
                struct __KzObject<F0> {
                    m0: F0,
                }
                impl<F0: ::core::ops::Fn() -> ::std::string::String + 'static> Source<::std::string::String> for __KzObject<F0> {
                    fn get(&self) -> ::std::string::String {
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
                let __kz_object17: ::std::rc::Rc<dyn Source<::std::string::String>> = ::std::rc::Rc::new(__KzObject {
                    m0: {
                        let __kz_self = self.clone();
                        move || -> ::std::string::String {
                            #[allow(unused_imports)]
                            use ::kompoz::runtime::kt::ext::*;
                            let _ = ();
                            ::kompoz::runtime::named_args!({ __kz_self.label() })
                        }
                    },
                });
                __kz_object17
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Labelled {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Labelled {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Labelled {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Labelled {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Labelled {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Labelled",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Labelled {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Labelled {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn generics() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Shelf(r), Labelled(r)), {
        let c = counting(3);
        c.get();
        return ::kompoz::runtime::kt::KtList::join_to_string(
            &::kompoz::runtime::kt::list_of([
                source_of(::std::string::String::from("a")).get(),
                ::kompoz::runtime::kt::to_string(&c.get()),
                ::kompoz::runtime::kt::to_string(&helped('h').get()),
                ::kompoz::runtime::kt::to_string(&local_holder(4.5).get()),
                ::kompoz::runtime::kt::to_string(&larger(2, 7).get()),
                larger(::std::string::String::from("pear"), ::std::string::String::from("apple")).get(),
                ::kompoz::runtime::kt::to_string(&Shelf(::kompoz::runtime::kt::list_of([1, 2])).boxed().get()),
                Labelled("own").source().get(),
                unrelated(1).get(),
            ]),
            " ",
            "",
            "",
            -1,
            "...",
            ::core::option::Option::None,
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn store_keys() -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(Cart()), {
        let store = ViewModelStore::new();
        store.put(::std::string::String::from("cart"), ::std::rc::Rc::new(Cart()));
        let n = ::kompoz::runtime::kt::KtList::size(&store.keys());
        store.clear();
        return n + ::kompoz::runtime::kt::KtList::size(&store.keys());
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn drag_kinds() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let data: DragData = DragData::of(&ClipEntry::with_plain_text("plum"));
        let kind = {
            let __kz_w18 = data.clone();
            if let data @ DragData::Text { .. } = ::core::clone::Clone::clone(&__kz_w18) {
                ::kompoz::runtime::kt::template!("text ", data.read_text())
            } else if let DragData::FilesList { .. } = &__kz_w18 {
                ::std::string::String::from("files")
            } else {
                ::std::string::String::from("other")
            }
        };
        let image = ::kompoz::runtime::kt::safe!(
            (match ::core::clone::Clone::clone(&data) {
                __kz_v19 @ DragData::Image { .. } => ::core::option::Option::Some(__kz_v19),
                _ => ::core::option::Option::None,
            }),
            |__kz_it20| __kz_it20.read_image()
        );
        let is_text = ::core::matches!(&data, DragData::Text { .. });
        let data = match match ::core::clone::Clone::clone(&data) {
            __kz_v21 @ DragData::Text { .. } => ::core::option::Option::Some(__kz_v21),
            _ => ::core::option::Option::None,
        } {
            ::core::option::Option::Some(__kz_cast) => __kz_cast,
            ::core::option::Option::None => {
                return ::std::string::String::from("not text");
            }
        };
        return ::kompoz::runtime::kt::template!(
            kind,
            " ",
            (image.is_none()),
            " ",
            is_text,
            " ",
            data.best_mime_type()
        );
    })
}
