::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzBookcase {
    sample: ::kompoz::runtime::kt::KtVal<BookcaseEntry>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Bookcase {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzBookcase>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Bookcase() -> Bookcase {
    Bookcase::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Bookcase {
    #[doc(hidden)]
    pub fn __kz_new() -> Bookcase {
        ::kompoz::runtime::kt::kt_class_named::<Bookcase>(
            ::core::option::Option::Some("Bookcase"),
            ::core::option::Option::Some("Bookcase"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Bookcase>(::core::option::Option::None);
        let __kz_this =
            Bookcase { __kz_this: ::std::rc::Rc::new(__KzBookcase { sample: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(BookcaseEntry(r)), {
            self.__kz_this.sample.init(BookcaseEntry("örnek"));
        })
    }
    pub fn sample(&self) -> BookcaseEntry {
        self.__kz_this.sample.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Bookcase {
    pub fn named(&self, e: BookcaseEntry) -> ::std::string::String {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ e.title() })
    }
    pub fn row(&self) -> BookcaseRow {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(BookcaseEntry(r), BookcaseRow(r)), {
            BookcaseRow(::kompoz::runtime::kt::list_of([self.sample(), BookcaseEntry("ikinci")]))
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Bookcase {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Bookcase {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Bookcase {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Bookcase {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Bookcase {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Bookcase",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Bookcase {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Bookcase {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub struct BookcaseEntry {
    pub title: ::std::string::String,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn BookcaseEntry(title: impl ::core::convert::Into<::std::string::String>) -> BookcaseEntry {
    let title: ::std::string::String = ::core::convert::Into::into(title);
    BookcaseEntry::__kz_new(title)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl BookcaseEntry {
    #[doc(hidden)]
    pub fn __kz_new(title: ::std::string::String) -> BookcaseEntry {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<BookcaseEntry>(
            ::core::option::Option::Some("Entry"),
            ::core::option::Option::Some("Bookcase.Entry"),
        );
        ::kompoz::runtime::kt::kt_object_class::<BookcaseEntry>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(BookcaseEntry(r)), { BookcaseEntry { title } })
    }
    pub fn title(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.title)
    }
    pub fn component1(&self) -> ::std::string::String {
        self.title()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl BookcaseEntry {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . title))] title: ::std::string::String,
    ) -> BookcaseEntry {
        BookcaseEntry::__kz_new(title)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for BookcaseEntry {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.title, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for BookcaseEntry {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for BookcaseEntry {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for BookcaseEntry {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Entry(");
        __kz_out.push_str("title=");
        (&::kompoz::runtime::kt::KtProbe(&self.title)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for BookcaseEntry {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for BookcaseEntry {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait BookcasePicker: ::kompoz::runtime::kt::KtObject {
    fn pick(&self, e: BookcaseEntry) -> bool;
    fn first(&self) -> BookcaseEntry;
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
impl ::core::cmp::PartialEq for dyn BookcasePicker {
    fn eq(&self, other: &Self) -> bool {
        BookcasePicker::__kz_eq(self, BookcasePicker::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn BookcasePicker {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn BookcasePicker {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(BookcasePicker::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn BookcasePicker {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        BookcasePicker::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn BookcasePicker {
    fn kt_hash_code(&self) -> i32 {
        BookcasePicker::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn BookcasePicker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn BookcasePicker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn BookcasePicker {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(BookcasePicker::__kz_object(self), || {
            BookcasePicker::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzBookcaseRow {
    entries: ::kompoz::runtime::kt::KtVal<::std::vec::Vec<BookcaseEntry>>,
    last: ::kompoz::runtime::kt::KtVar<::core::option::Option<BookcaseEntry>>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct BookcaseRow {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzBookcaseRow>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn BookcaseRow(entries: ::std::vec::Vec<BookcaseEntry>) -> BookcaseRow {
    BookcaseRow::__kz_new(entries)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl BookcaseRow {
    #[doc(hidden)]
    pub fn __kz_new(entries: ::std::vec::Vec<BookcaseEntry>) -> BookcaseRow {
        ::kompoz::runtime::kt::kt_class_named::<BookcaseRow>(
            ::core::option::Option::Some("Row"),
            ::core::option::Option::Some("Bookcase.Row"),
        );
        ::kompoz::runtime::kt::kt_object_class::<BookcaseRow>(::core::option::Option::None);
        let __kz_this = BookcaseRow {
            __kz_this: ::std::rc::Rc::new(__KzBookcaseRow {
                entries: ::kompoz::runtime::kt::KtVal::new(),
                last: ::kompoz::runtime::kt::KtVar::new(),
            }),
        };
        __kz_this.__kz_init(entries);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, entries: ::std::vec::Vec<BookcaseEntry>) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.entries.init(::core::clone::Clone::clone(&entries));
        ::kompoz::runtime::named_args!({
            self.__kz_this.last.set(::core::option::Option::None);
        })
    }
    pub fn entries(&self) -> ::std::vec::Vec<BookcaseEntry> {
        self.__kz_this.entries.get()
    }
    pub fn last(&self) -> ::core::option::Option<BookcaseEntry> {
        self.__kz_this.last.get()
    }
    pub fn set_last(&self, value: ::core::option::Option<BookcaseEntry>) {
        self.__kz_this.last.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl BookcaseRow {
    pub fn top(&self) -> BookcaseEntry {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtList::get(&self.entries(), 0) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for BookcaseRow {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for BookcaseRow {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for BookcaseRow {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for BookcaseRow {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for BookcaseRow {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Row",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for BookcaseRow {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for BookcaseRow {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzDepot {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Depot {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzDepot>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Depot() -> Depot {
    Depot::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Depot {
    #[doc(hidden)]
    pub fn __kz_new() -> Depot {
        ::kompoz::runtime::kt::kt_class_named::<Depot>(
            ::core::option::Option::Some("Depot"),
            ::core::option::Option::Some("Depot"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Depot>(::core::option::Option::None);
        let __kz_this = Depot { __kz_this: ::std::rc::Rc::new(__KzDepot {}) };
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
impl Depot {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Depot {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Depot {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Depot {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Depot {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Depot {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Depot",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Depot {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Depot {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub struct DepotEntry {
    pub count: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn DepotEntry(count: i32) -> DepotEntry {
    DepotEntry::__kz_new(count)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DepotEntry {
    #[doc(hidden)]
    pub fn __kz_new(count: i32) -> DepotEntry {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<DepotEntry>(
            ::core::option::Option::Some("Entry"),
            ::core::option::Option::Some("Depot.Entry"),
        );
        ::kompoz::runtime::kt::kt_object_class::<DepotEntry>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(DepotEntry(r)), { DepotEntry { count } })
    }
    pub fn count(&self) -> i32 {
        self.count
    }
    pub fn component1(&self) -> i32 {
        self.count()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl DepotEntry {
    pub fn copy(&self, # [default (self . count)] count: i32) -> DepotEntry {
        DepotEntry::__kz_new(count)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for DepotEntry {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.count, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for DepotEntry {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for DepotEntry {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for DepotEntry {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Entry(");
        __kz_out.push_str("count=");
        (&::kompoz::runtime::kt::KtProbe(&self.count)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for DepotEntry {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for DepotEntry {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait DepotMaker: ::kompoz::runtime::kt::KtObject {
    fn __kz_depot_maker_make(&self, n: i32) -> DepotEntry {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(DepotEntry(r)), { DepotEntry(n) })
    }
    fn make(&self, n: i32) -> DepotEntry {
        self.__kz_depot_maker_make(n)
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
impl ::core::cmp::PartialEq for dyn DepotMaker {
    fn eq(&self, other: &Self) -> bool {
        DepotMaker::__kz_eq(self, DepotMaker::__kz_object(other))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for dyn DepotMaker {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for dyn DepotMaker {
    fn hash<__KzH: ::core::hash::Hasher>(&self, state: &mut __KzH) {
        state.write_i32(DepotMaker::__kz_hash_code(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for dyn DepotMaker {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        DepotMaker::__kz_write(self, __kz_out)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for dyn DepotMaker {
    fn kt_hash_code(&self) -> i32 {
        DepotMaker::__kz_hash_code(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for dyn DepotMaker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for dyn DepotMaker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl<__KzT: ::core::any::Any + ::core::clone::Clone> ::kompoz::runtime::kt::KtAs<__KzT> for dyn DepotMaker {
    fn kt_as_safe(&self) -> ::core::option::Option<__KzT> {
        ::kompoz::runtime::kt::kt_dyn_as::<__KzT>(DepotMaker::__kz_object(self), || {
            DepotMaker::__kz_cast(self, ::core::any::TypeId::of::<__KzT>())
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzPicky {
    first: ::kompoz::runtime::kt::KtVal<BookcaseEntry>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Picky {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzPicky>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Picky() -> Picky {
    Picky::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Picky {
    #[doc(hidden)]
    pub fn __kz_new() -> Picky {
        ::kompoz::runtime::kt::kt_class_named::<Picky>(
            ::core::option::Option::Some("Picky"),
            ::core::option::Option::Some("Picky"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Picky>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Picky>(), |__kz_o| {
                BookcasePicker::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Picky>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Picky>().is_some_and(|__kz_a| BookcasePicker::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this =
            Picky { __kz_this: ::std::rc::Rc::new(__KzPicky { first: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(BookcaseEntry(r)), {
            self.__kz_this.first.init(BookcaseEntry("ilk"));
        })
    }
    pub fn first(&self) -> BookcaseEntry {
        self.__kz_this.first.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Picky {
    pub fn pick(&self, e: BookcaseEntry) -> bool {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        let _ = (&e,);
        ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtStr::length(&e.title()) >= 5 })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Picky {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Picky {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Picky {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Picky {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Picky {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Picky",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Picky {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Picky {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl BookcasePicker for Picky {
    fn pick(&self, e: BookcaseEntry) -> bool {
        Picky::pick(self, e)
    }
    fn first(&self) -> BookcaseEntry {
        Picky::first(self)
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn BookcasePicker>>() {
            let o: ::std::rc::Rc<dyn BookcasePicker> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Picky> for ::std::rc::Rc<dyn BookcasePicker> {
    fn eq(&self, other: &Picky) -> bool {
        BookcasePicker::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn BookcasePicker>> for Picky {
    fn eq(&self, other: &::std::rc::Rc<dyn BookcasePicker>) -> bool {
        BookcasePicker::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn BookcasePicker>> for Picky {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn BookcasePicker>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzFactory {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Factory {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzFactory>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Factory() -> Factory {
    Factory::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Factory {
    #[doc(hidden)]
    pub fn __kz_new() -> Factory {
        ::kompoz::runtime::kt::kt_class_named::<Factory>(
            ::core::option::Option::Some("Factory"),
            ::core::option::Option::Some("Factory"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Factory>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Factory>(), |__kz_o| {
                DepotMaker::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Factory>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Factory>().is_some_and(|__kz_a| DepotMaker::__kz_eq(__kz_a, __kz_b))
        }));
        let __kz_this = Factory { __kz_this: ::std::rc::Rc::new(__KzFactory {}) };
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
impl Factory {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Factory {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Factory {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Factory {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Factory {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Factory {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Factory",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Factory {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Factory {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl DepotMaker for Factory {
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
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn DepotMaker>>() {
            let o: ::std::rc::Rc<dyn DepotMaker> = ::std::rc::Rc::new(::core::clone::Clone::clone(self));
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
impl ::core::cmp::PartialEq<Factory> for ::std::rc::Rc<dyn DepotMaker> {
    fn eq(&self, other: &Factory) -> bool {
        DepotMaker::__kz_eq(&**self, other)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<::std::rc::Rc<dyn DepotMaker>> for Factory {
    fn eq(&self, other: &::std::rc::Rc<dyn DepotMaker>) -> bool {
        DepotMaker::__kz_eq(&**other, self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<::std::rc::Rc<dyn DepotMaker>> for Factory {
    fn kt_as_safe(&self) -> ::core::option::Option<::std::rc::Rc<dyn DepotMaker>> {
        ::core::option::Option::Some(::std::rc::Rc::new(::core::clone::Clone::clone(self)))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn archive_entry_path(e: ::kompoz::archive::Entry) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ ::core::clone::Clone::clone(&(e).path) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(Bookcase(), BookcaseEntry(r), Picky(), Factory()))]
pub fn NestedScopes() {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let bookcase = remember(|| Bookcase());
    let row = bookcase.row();
    row.set_last(::core::option::Option::Some(BookcaseEntry("son")));
    let any = {
        #[allow(non_camel_case_types)]
        struct __KzObject<F0> {
            m0: F0,
            p1: BookcaseEntry,
        }
        impl<F0: ::core::ops::Fn(BookcaseEntry) -> bool + 'static> BookcasePicker for __KzObject<F0> {
            fn pick(&self, e: BookcaseEntry) -> bool {
                (self.m0)(e)
            }
            fn first(&self) -> BookcaseEntry {
                ::core::clone::Clone::clone(&self.p1)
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
        let __kz_object1: ::std::rc::Rc<dyn BookcasePicker> = ::std::rc::Rc::new(__KzObject {
            m0: {
                move |e: BookcaseEntry| -> bool {
                    #[allow(unused_imports)]
                    use ::kompoz::runtime::kt::ext::*;
                    let _ = (&e,);
                    ::kompoz::runtime::named_args!({ true })
                }
            },
            p1: BookcaseEntry("bir"),
        });
        __kz_object1
    };
    Text(::kompoz::runtime::kt::template!(
        "kapsam ",
        bookcase.named(bookcase.sample()),
        " ",
        row.top().title(),
        " ",
        ::kompoz::runtime::kt::safe!(row.last(), |__kz_it2| ::std::borrow::ToOwned::to_owned(
            ::core::convert::AsRef::<str>::as_ref(&__kz_it2.title())
        )),
        " ",
        any.pick(bookcase.sample()),
        " ",
        any.first().title(),
        " ",
        Picky().pick(bookcase.sample()),
        " ",
        Picky().first().title(),
        " ",
        Factory().make(3).count()
    ));
}
