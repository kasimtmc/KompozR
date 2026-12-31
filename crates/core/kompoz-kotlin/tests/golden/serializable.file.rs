::kompoz::__kompoz_feature_json!("Json");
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
#[serial_name("golden.Status")]
#[allow(non_camel_case_types)]
pub enum Status {
    ACTIVE,
    #[serial_name("on_hold")]
    ON_HOLD,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Status {
    #[doc = r" The entry's name (Kotlin's `name`)."]
    pub fn name(self) -> ::std::string::String {
        ::std::string::String::from(match self {
            Status::ACTIVE => "ACTIVE",
            Status::ON_HOLD => "ON_HOLD",
        })
    }
    #[doc = r" Its place among the entries (Kotlin's `ordinal`)."]
    pub fn ordinal(self) -> i32 {
        self as i32
    }
    #[doc = r" The entries in order (Kotlin's `entries`)."]
    pub fn entries() -> ::std::vec::Vec<Status> {
        ::std::vec![Status::ACTIVE, Status::ON_HOLD]
    }
    #[doc = r" The entries in order (Kotlin's `values()`)."]
    pub fn values() -> ::std::vec::Vec<Status> {
        ::std::vec![Status::ACTIVE, Status::ON_HOLD]
    }
    #[doc = r" The entry of a name (Kotlin's `valueOf`: an IllegalArgumentException for another name)."]
    #[track_caller]
    pub fn value_of(value: impl ::core::convert::Into<::std::string::String>) -> Status {
        let value: ::std::string::String = value.into();
        match value.as_str() {
            "ACTIVE" => Status::ACTIVE,
            "ON_HOLD" => Status::ON_HOLD,
            _ => ::kompoz::runtime::kt::panic_kt(
                "IllegalArgumentException",
                &::std::format!("{}{}", "No enum constant Status.", value),
            ),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Status {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Status {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Status {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&self.name());
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Status {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&self.name())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Status {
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
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: runtime :: Saveable)]
pub struct User {
    pub id: i64,
    pub name: ::std::string::String,
    # [saveable (default = :: core :: option :: Option :: None)]
    pub email: ::core::option::Option<::std::string::String>,
    # [saveable (default = :: kompoz :: runtime :: kt :: empty_list ())]
    pub tags: ::std::vec::Vec<::std::string::String>,
    # [saveable (default = Status :: ACTIVE)]
    pub status: Status,
    #[saveable(skip, default = 0)]
    pub cached: i32,
    # [saveable (default = :: kompoz :: runtime :: kt :: KtShared :: new (0))]
    pub visits: ::kompoz::runtime::kt::KtShared<i32>,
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
#[::kompoz::runtime::named(type)]
pub fn User(
    id: i64,
    name: impl ::core::convert::Into<::std::string::String>,
    #[default(::core::option::Option::None)] email: ::core::option::Option<::std::string::String>,
    #[default(::kompoz::runtime::kt::empty_list())] tags: ::std::vec::Vec<::std::string::String>,
    #[default(Status::ACTIVE)] status: Status,
    #[default(0)] cached: i32,
    #[default(0)] visits: i32,
) -> User {
    let name: ::std::string::String = ::core::convert::Into::into(name);
    User::__kz_new(id, name, email, tags, status, cached, visits)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl User {
    #[doc(hidden)]
    pub fn __kz_new(
        id: i64,
        name: ::std::string::String,
        email: ::core::option::Option<::std::string::String>,
        tags: ::std::vec::Vec<::std::string::String>,
        status: Status,
        cached: i32,
        visits: i32,
    ) -> User {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<User>(
            ::core::option::Option::Some("User"),
            ::core::option::Option::Some("golden.User"),
        );
        ::kompoz::runtime::kt::kt_object_class::<User>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(User(rrddddd)), {
            User { id, name, email, tags, status, cached, visits: ::kompoz::runtime::kt::KtShared::new(visits) }
        })
    }
    pub fn id(&self) -> i64 {
        self.id
    }
    pub fn name(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.name)
    }
    pub fn email(&self) -> ::core::option::Option<::std::string::String> {
        ::core::clone::Clone::clone(&self.email)
    }
    pub fn tags(&self) -> ::std::vec::Vec<::std::string::String> {
        ::core::clone::Clone::clone(&self.tags)
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn cached(&self) -> i32 {
        self.cached
    }
    pub fn visits(&self) -> i32 {
        self.visits.get()
    }
    pub fn set_visits(&self, value: i32) {
        self.visits.set(value)
    }
    pub fn component1(&self) -> i64 {
        self.id()
    }
    pub fn component2(&self) -> ::std::string::String {
        self.name()
    }
    pub fn component3(&self) -> ::core::option::Option<::std::string::String> {
        self.email()
    }
    pub fn component4(&self) -> ::std::vec::Vec<::std::string::String> {
        self.tags()
    }
    pub fn component5(&self) -> Status {
        self.status()
    }
    pub fn component6(&self) -> i32 {
        self.cached()
    }
    pub fn component7(&self) -> i32 {
        self.visits()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl User {
    pub fn copy(
        &self,
        # [default (self . id)] id: i64,
        # [default (:: core :: clone :: Clone :: clone (& self . name))] name: ::std::string::String,
        # [default (:: core :: clone :: Clone :: clone (& self . email))] email: ::core::option::Option<
            ::std::string::String,
        >,
        # [default (:: core :: clone :: Clone :: clone (& self . tags))] tags: ::std::vec::Vec<::std::string::String>,
        # [default (self . status)] status: Status,
        # [default (self . cached)] cached: i32,
        # [default (self . visits . get ())] visits: i32,
    ) -> User {
        User::__kz_new(id, name, email, tags, status, cached, visits)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for User {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.id, state);
        ::core::hash::Hash::hash(&self.name, state);
        ::core::hash::Hash::hash(&self.email, state);
        ::core::hash::Hash::hash(&self.tags, state);
        ::core::hash::Hash::hash(&self.status, state);
        ::core::hash::Hash::hash(&self.cached, state);
        ::core::hash::Hash::hash(&self.visits, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for User {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for User {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for User {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("User(");
        __kz_out.push_str("id=");
        (&::kompoz::runtime::kt::KtProbe(&self.id)).kt_write_probe(__kz_out);
        __kz_out.push_str(", name=");
        (&::kompoz::runtime::kt::KtProbe(&self.name)).kt_write_probe(__kz_out);
        __kz_out.push_str(", email=");
        (&::kompoz::runtime::kt::KtProbe(&self.email)).kt_write_probe(__kz_out);
        __kz_out.push_str(", tags=");
        (&::kompoz::runtime::kt::KtProbe(&self.tags)).kt_write_probe(__kz_out);
        __kz_out.push_str(", status=");
        (&::kompoz::runtime::kt::KtProbe(&self.status)).kt_write_probe(__kz_out);
        __kz_out.push_str(", cached=");
        (&::kompoz::runtime::kt::KtProbe(&self.cached)).kt_write_probe(__kz_out);
        __kz_out.push_str(", visits=");
        (&::kompoz::runtime::kt::KtProbe(&self.visits)).kt_write_probe(__kz_out);
        __kz_out.push(')');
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
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.User")] # [kotlin_floats] struct __KzUserJson { # [serial_name ("id")] __kz_0 : i64 , # [serial_name ("name")] __kz_1 : :: std :: string :: String , # [serial_name ("e_mail")] # [default_value (:: core :: option :: Option :: None)] __kz_2 : :: core :: option :: Option < :: std :: string :: String > , # [serial_name ("tags")] # [default_value (:: kompoz :: runtime :: kt :: empty_list ())] __kz_3 : :: std :: vec :: Vec < :: std :: string :: String > , # [serial_name ("status")] # [default_value (Status :: ACTIVE)] __kz_4 : Status , # [serial_name ("visits")] # [default_value (0)] __kz_6 : i32 } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for User { const IS_NULLABLE : bool = < __KzUserJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzUserJson { __kz_0 : self . id () , __kz_1 : self . name () , __kz_2 : self . email () , __kz_3 : self . tags () , __kz_4 : self . status () , __kz_6 : self . visits () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzUserJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (User :: __kz_new (__kz_v . __kz_0 , __kz_v . __kz_1 , __kz_v . __kz_2 , __kz_v . __kz_3 , __kz_v . __kz_4 , 0 , __kz_v . __kz_6)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzUserJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct ShapeBase {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        ShapeBase {}
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait ShapeOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_shape(&self) -> &ShapeBase;
    #[doc(hidden)]
    fn __kz_shape_init(&self) {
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
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinSerializable)]
#[serial_name("golden.Shape")]
pub enum Shape {
    #[serial_name("circle")]
    Circle(ShapeCircle),
    #[serial_name("golden.Shape.Rect")]
    Rect(ShapeRect),
    #[serial_name("golden.Shape.Empty")]
    Empty(ShapeEmpty),
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<ShapeCircle> for Shape {
    fn from(value: ShapeCircle) -> Shape {
        Shape::Circle(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<ShapeCircle> for Shape {
    fn kt_as_safe(&self) -> ::core::option::Option<ShapeCircle> {
        match self {
            Shape::Circle(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<ShapeCircle> for Shape {
    fn eq(&self, other: &ShapeCircle) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Shape::Circle(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Shape> for ShapeCircle {
    fn eq(&self, other: &Shape) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<ShapeRect> for Shape {
    fn from(value: ShapeRect) -> Shape {
        Shape::Rect(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<ShapeRect> for Shape {
    fn kt_as_safe(&self) -> ::core::option::Option<ShapeRect> {
        match self {
            Shape::Rect(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<ShapeRect> for Shape {
    fn eq(&self, other: &ShapeRect) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Shape::Rect(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Shape> for ShapeRect {
    fn eq(&self, other: &Shape) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<ShapeEmpty> for Shape {
    fn from(value: ShapeEmpty) -> Shape {
        Shape::Empty(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<ShapeEmpty> for Shape {
    fn kt_as_safe(&self) -> ::core::option::Option<ShapeEmpty> {
        match self {
            Shape::Empty(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<ShapeEmpty> for Shape {
    fn eq(&self, other: &ShapeEmpty) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Shape::Empty(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Shape> for ShapeEmpty {
    fn eq(&self, other: &Shape) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Shape {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        match self {
            Shape::Circle(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
            Shape::Rect(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
            Shape::Empty(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
        }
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
        match self {
            Shape::Circle(v) => ShapeOpen::__kz_shape(v),
            Shape::Rect(v) => ShapeOpen::__kz_shape(v),
            Shape::Empty(v) => ShapeOpen::__kz_shape(v),
        }
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self)
            || match self {
                Shape::Circle(v) => ShapeOpen::__kz_eq(v, other),
                Shape::Rect(v) => ShapeOpen::__kz_eq(v, other),
                Shape::Empty(v) => ShapeOpen::__kz_eq(v, other),
            }
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = &to;
        match self {
            Shape::Circle(v) => ShapeOpen::__kz_cast(v, to),
            Shape::Rect(v) => ShapeOpen::__kz_cast(v, to),
            Shape::Empty(v) => ShapeOpen::__kz_cast(v, to),
        }
    }
    fn __kz_hash_code(&self) -> i32 {
        match self {
            Shape::Circle(v) => ShapeOpen::__kz_hash_code(v),
            Shape::Rect(v) => ShapeOpen::__kz_hash_code(v),
            Shape::Empty(v) => ShapeOpen::__kz_hash_code(v),
        }
    }
    fn __kz_shape_init(&self) {}
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Shape {
    fn descriptor() -> ::kompoz::runtime::SerialDescriptor {
        ::kompoz::runtime::SerialDescriptor::new(
            ::core::any::type_name::<Self>(),
            ::kompoz::runtime::SerialKind::Contextual,
        )
    }
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        match self {
            Shape::Circle(v) => ::kompoz::runtime::SavedValue::map::<&str>([
                ("type", ::kompoz::runtime::SavedValue::from("Circle")),
                ("value", ::kompoz::runtime::Saveable::save(v)),
            ]),
            Shape::Rect(v) => ::kompoz::runtime::SavedValue::map::<&str>([
                ("type", ::kompoz::runtime::SavedValue::from("Rect")),
                ("value", ::kompoz::runtime::Saveable::save(v)),
            ]),
            Shape::Empty(v) => ::kompoz::runtime::SavedValue::map::<&str>([
                ("type", ::kompoz::runtime::SavedValue::from("Empty")),
                ("value", ::kompoz::runtime::Saveable::save(v)),
            ]),
        }
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_value = __kz_saved.get("value");
        match __kz_saved.get("type").as_str()? {
            "Circle" => <ShapeCircle as ::kompoz::runtime::Saveable>::restore(__kz_value).map(Shape::Circle),
            "Rect" => <ShapeRect as ::kompoz::runtime::Saveable>::restore(__kz_value).map(Shape::Rect),
            "Empty" => <ShapeEmpty as ::kompoz::runtime::Saveable>::restore(__kz_value).map(Shape::Empty),
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Shape {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: kompoz :: runtime :: Saveable)]
pub struct ShapeCircle {
    pub radius: f64,
    # [saveable (skip , default = :: std :: rc :: Rc :: new (ShapeBase :: __kz_empty ()))]
    #[doc(hidden)]
    pub __kz_super: ::std::rc::Rc<ShapeBase>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeCircle {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn ShapeCircle(radius: f64) -> ShapeCircle {
    ShapeCircle::__kz_new(radius)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeCircle {
    #[doc(hidden)]
    pub fn __kz_new(radius: f64) -> ShapeCircle {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<ShapeCircle>(
            ::core::option::Option::Some("Circle"),
            ::core::option::Option::Some("golden.Shape.Circle"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<ShapeCircle>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<ShapeCircle>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<ShapeCircle>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<ShapeCircle>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!(types(ShapeCircle(r)), {
            let __kz_v = ShapeCircle { radius: radius, __kz_super: ::std::rc::Rc::new(ShapeBase::__kz_empty()) };
            ShapeOpen::__kz_shape_init(&__kz_v);
            __kz_v
        })
    }
    pub fn radius(&self) -> f64 {
        self.radius
    }
    pub fn component1(&self) -> f64 {
        self.radius()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ShapeCircle {
    pub fn copy(&self, # [default (self . radius)] radius: f64) -> ShapeCircle {
        ShapeCircle::__kz_new(radius)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for ShapeCircle {
    fn eq(&self, other: &Self) -> bool {
        true && ::kompoz::runtime::kt::KtBits::kt_bits(&self.radius)
            == ::kompoz::runtime::kt::KtBits::kt_bits(&other.radius)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for ShapeCircle {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&::kompoz::runtime::kt::KtBits::kt_bits(&self.radius), state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for ShapeCircle {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ShapeCircle {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ShapeCircle {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Circle(");
        __kz_out.push_str("radius=");
        (&::kompoz::runtime::kt::KtProbe(&self.radius)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ShapeCircle {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ShapeCircle {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeOpen for ShapeCircle {
    fn __kz_shape(&self) -> &ShapeBase {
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
        if to == ::core::any::TypeId::of::<Shape>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(<Shape as ::core::convert::From<Self>>::from(
                ::core::clone::Clone::clone(self),
            )));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("circle")] # [kotlin_floats] struct __KzShapeCircleJson { # [serial_name ("radius")] __kz_0 : f64 } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for ShapeCircle { const IS_NULLABLE : bool = < __KzShapeCircleJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzShapeCircleJson { __kz_0 : self . radius () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzShapeCircleJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (ShapeCircle :: __kz_new (__kz_v . __kz_0)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzShapeCircleJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: kompoz :: runtime :: Saveable)]
pub struct ShapeRect {
    pub w: i32,
    pub h: i32,
    # [saveable (skip , default = :: std :: rc :: Rc :: new (ShapeBase :: __kz_empty ()))]
    #[doc(hidden)]
    pub __kz_super: ::std::rc::Rc<ShapeBase>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeRect {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn ShapeRect(w: i32, h: i32) -> ShapeRect {
    ShapeRect::__kz_new(w, h)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeRect {
    #[doc(hidden)]
    pub fn __kz_new(w: i32, h: i32) -> ShapeRect {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<ShapeRect>(
            ::core::option::Option::Some("Rect"),
            ::core::option::Option::Some("golden.Shape.Rect"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<ShapeRect>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<ShapeRect>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<ShapeRect>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<ShapeRect>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!(types(ShapeRect(rr)), {
            let __kz_v = ShapeRect { w: w, h: h, __kz_super: ::std::rc::Rc::new(ShapeBase::__kz_empty()) };
            ShapeOpen::__kz_shape_init(&__kz_v);
            __kz_v
        })
    }
    pub fn w(&self) -> i32 {
        self.w
    }
    pub fn h(&self) -> i32 {
        self.h
    }
    pub fn component1(&self) -> i32 {
        self.w()
    }
    pub fn component2(&self) -> i32 {
        self.h()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ShapeRect {
    pub fn copy(&self, # [default (self . w)] w: i32, # [default (self . h)] h: i32) -> ShapeRect {
        ShapeRect::__kz_new(w, h)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for ShapeRect {
    fn eq(&self, other: &Self) -> bool {
        true && self.w == other.w && self.h == other.h
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for ShapeRect {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.w, state);
        ::core::hash::Hash::hash(&self.h, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for ShapeRect {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ShapeRect {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ShapeRect {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Rect(");
        __kz_out.push_str("w=");
        (&::kompoz::runtime::kt::KtProbe(&self.w)).kt_write_probe(__kz_out);
        __kz_out.push_str(", h=");
        (&::kompoz::runtime::kt::KtProbe(&self.h)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ShapeRect {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ShapeRect {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeOpen for ShapeRect {
    fn __kz_shape(&self) -> &ShapeBase {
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
        if to == ::core::any::TypeId::of::<Shape>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(<Shape as ::core::convert::From<Self>>::from(
                ::core::clone::Clone::clone(self),
            )));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Shape.Rect")] # [kotlin_floats] struct __KzShapeRectJson { # [serial_name ("w")] __kz_0 : i32 , # [serial_name ("h")] __kz_1 : i32 } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for ShapeRect { const IS_NULLABLE : bool = < __KzShapeRectJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzShapeRectJson { __kz_0 : self . w () , __kz_1 : self . h () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzShapeRectJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (ShapeRect :: __kz_new (__kz_v . __kz_0 , __kz_v . __kz_1)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzShapeRectJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzShapeEmpty {
    #[doc(hidden)]
    pub __kz_super: ShapeBase,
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
# [saveable (object = ShapeEmpty :: __kz_object ())]
# [route (object = ShapeEmpty :: __kz_object ())]
pub struct ShapeEmpty {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeEmpty {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for ShapeEmpty {
    fn default() -> Self {
        ShapeEmpty::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeEmpty {
    #[doc(hidden)]
    pub fn __kz_object() -> ShapeEmpty {
        let _ = Self::__kz_state();
        ShapeEmpty {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzShapeEmpty {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzShapeEmpty > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE
            .with(|s| s.get(|| __KzShapeEmpty { __kz_super: ShapeBase::__kz_empty() }, |_| ShapeEmpty {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<ShapeEmpty>(
            ::core::option::Option::Some("Empty"),
            ::core::option::Option::Some("golden.Shape.Empty"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<ShapeEmpty>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<ShapeEmpty>(), |__kz_o| {
                ShapeOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<ShapeEmpty>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<ShapeEmpty>().is_some_and(|__kz_a| ShapeOpen::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!({
            ShapeOpen::__kz_shape_init(self);
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl ShapeEmpty {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for ShapeEmpty {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzShapeEmpty as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for ShapeEmpty {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str("Empty");
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for ShapeEmpty {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for ShapeEmpty {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ShapeOpen for ShapeEmpty {
    fn __kz_shape(&self) -> &ShapeBase {
        &Self::__kz_state().__kz_super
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
        if to == ::core::any::TypeId::of::<Shape>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(<Shape as ::core::convert::From<Self>>::from(
                ::core::clone::Clone::clone(self),
            )));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Shape.Empty")] # [kotlin_floats] struct __KzShapeEmptyJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for ShapeEmpty { const IS_NULLABLE : bool = < __KzShapeEmptyJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzShapeEmptyJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzShapeEmptyJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (ShapeEmpty :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzShapeEmptyJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: runtime :: Saveable)]
pub struct KtBox {
    pub shapes: ::std::vec::Vec<Shape>,
    # [saveable (default = :: kompoz :: runtime :: kt :: empty_map ())]
    pub scores: ::kompoz::runtime::kt::KtMap<::std::string::String, i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl KtBox {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn KtBox(
    shapes: ::std::vec::Vec<Shape>,
    #[default(::kompoz::runtime::kt::empty_map())] scores: ::kompoz::runtime::kt::KtMap<::std::string::String, i32>,
) -> KtBox {
    KtBox::__kz_new(shapes, scores)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl KtBox {
    #[doc(hidden)]
    pub fn __kz_new(
        shapes: ::std::vec::Vec<Shape>,
        scores: ::kompoz::runtime::kt::KtMap<::std::string::String, i32>,
    ) -> KtBox {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<KtBox>(
            ::core::option::Option::Some("Box"),
            ::core::option::Option::Some("golden.Box"),
        );
        ::kompoz::runtime::kt::kt_object_class::<KtBox>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(KtBox(rd)), { KtBox { shapes, scores } })
    }
    pub fn shapes(&self) -> ::std::vec::Vec<Shape> {
        ::core::clone::Clone::clone(&self.shapes)
    }
    pub fn scores(&self) -> ::kompoz::runtime::kt::KtMap<::std::string::String, i32> {
        ::core::clone::Clone::clone(&self.scores)
    }
    pub fn component1(&self) -> ::std::vec::Vec<Shape> {
        self.shapes()
    }
    pub fn component2(&self) -> ::kompoz::runtime::kt::KtMap<::std::string::String, i32> {
        self.scores()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl KtBox {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . shapes))] shapes: ::std::vec::Vec<Shape>,
        # [default (:: core :: clone :: Clone :: clone (& self . scores))] scores: ::kompoz::runtime::kt::KtMap<
            ::std::string::String,
            i32,
        >,
    ) -> KtBox {
        KtBox::__kz_new(shapes, scores)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for KtBox {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::KtHashCode::kt_hash_code(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for KtBox {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Box(");
        __kz_out.push_str("shapes=");
        (&::kompoz::runtime::kt::KtProbe(&self.shapes)).kt_write_probe(__kz_out);
        __kz_out.push_str(", scores=");
        (&::kompoz::runtime::kt::KtProbe(&self.scores)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for KtBox {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for KtBox {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Box")] # [kotlin_floats] struct __KzKtBoxJson { # [serial_name ("shapes")] __kz_0 : :: std :: vec :: Vec < Shape > , # [serial_name ("scores")] # [default_value (:: kompoz :: runtime :: kt :: empty_map ())] __kz_1 : :: kompoz :: runtime :: kt :: KtMap < :: std :: string :: String , i32 > } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for KtBox { const IS_NULLABLE : bool = < __KzKtBoxJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzKtBoxJson { __kz_0 : self . shapes () , __kz_1 : self . scores () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzKtBoxJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (KtBox :: __kz_new (__kz_v . __kz_0 , __kz_v . __kz_1)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzKtBoxJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
::kompoz::runtime::kt::thread_local! { # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] pub static lenient : Json = { # [allow (unused_imports)] use :: kompoz :: runtime :: kt :: ext :: * ; :: kompoz :: runtime :: named_args ! (Json :: new (| this | { this . set_ignore_unknown_keys (true) ; this . set_encode_defaults (true) ; })) } ; }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn encode_user(u: User) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ Json.encode_to_string(&u.clone()) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn decode_user(s: impl ::core::convert::Into<::std::string::String>) -> User {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let s: ::std::string::String = ::core::convert::Into::into(s);
    ::kompoz::runtime::named_args!(types(User(rrddddd)), { Json.decode_from_string::<User>(&s.clone()) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn encode_box(b: KtBox) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ lenient.with(::core::clone::Clone::clone).encode_to_string(&b.clone()) })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn decode_box(s: impl ::core::convert::Into<::std::string::String>) -> KtBox {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let s: ::std::string::String = ::core::convert::Into::into(s);
    ::kompoz::runtime::named_args!(types(KtBox(rd)), {
        lenient.with(::core::clone::Clone::clone).decode_from_string::<KtBox>(&s.clone())
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzAccount {
    owner: ::kompoz::runtime::kt::KtVal<::std::string::String>,
    balance: ::kompoz::runtime::kt::KtVar<i64>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: kompoz :: __KotlinRouteValue)]
pub struct Account {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzAccount>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Account(owner: impl ::core::convert::Into<::std::string::String>, #[default(0)] balance: i64) -> Account {
    let owner: ::std::string::String = ::core::convert::Into::into(owner);
    Account::__kz_new(owner, balance)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Account {
    #[doc(hidden)]
    pub fn __kz_new(owner: ::std::string::String, balance: i64) -> Account {
        ::kompoz::runtime::kt::kt_class_named::<Account>(
            ::core::option::Option::Some("Account"),
            ::core::option::Option::Some("golden.Account"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Account>(::core::option::Option::None);
        let __kz_this = Account {
            __kz_this: ::std::rc::Rc::new(__KzAccount {
                owner: ::kompoz::runtime::kt::KtVal::new(),
                balance: ::kompoz::runtime::kt::KtVar::new(),
            }),
        };
        __kz_this.__kz_init(owner, balance);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, owner: ::std::string::String, balance: i64) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.owner.init(::core::clone::Clone::clone(&owner));
        self.__kz_this.balance.set(balance);
        ::kompoz::runtime::named_args!({})
    }
    pub fn owner(&self) -> ::std::string::String {
        self.__kz_this.owner.get()
    }
    pub fn balance(&self) -> i64 {
        self.__kz_this.balance.get()
    }
    pub fn set_balance(&self, value: i64) {
        self.__kz_this.balance.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Account {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Account {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Account {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Account {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Account {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Account {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Account",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Account {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Account {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Account {
    fn descriptor() -> ::kompoz::runtime::SerialDescriptor {
        ::kompoz::runtime::SerialDescriptor::class(
            ::core::any::type_name::<Self>(),
            ::std::vec![
                ::kompoz::runtime::SerialElement::of::<::std::string::String>("owner", false),
                ::kompoz::runtime::SerialElement::of::<i64>("balance", false)
            ],
        )
    }
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        ::kompoz::runtime::SavedValue::map::<&str>([
            ("owner", ::kompoz::runtime::Saveable::save(&self.owner())),
            ("balance", ::kompoz::runtime::Saveable::save(&self.balance())),
        ])
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_map = __kz_saved.as_map()?;
        ::core::option::Option::Some(Account::__kz_new(
            <::std::string::String as ::kompoz::runtime::Saveable>::restore(__kz_map.get("owner")?)?,
            <i64 as ::kompoz::runtime::Saveable>::restore(__kz_map.get("balance")?)?,
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Account {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Account")] # [kotlin_floats] struct __KzAccountJson { # [serial_name ("owner")] __kz_0 : :: std :: string :: String , # [serial_name ("balance")] # [default_value (0)] __kz_1 : i64 } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for Account { const IS_NULLABLE : bool = < __KzAccountJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzAccountJson { __kz_0 : self . owner () , __kz_1 : self . balance () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzAccountJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (Account :: __kz_new (__kz_v . __kz_0 , __kz_v . __kz_1)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzAccountJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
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
#[serial_name("golden.Tier")]
#[allow(non_camel_case_types)]
pub enum Tier {
    FREE,
    #[serial_name("paid")]
    PAID,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Tier {
    #[doc = r" The entry's name (Kotlin's `name`)."]
    pub fn name(self) -> ::std::string::String {
        ::std::string::String::from(match self {
            Tier::FREE => "FREE",
            Tier::PAID => "PAID",
        })
    }
    #[doc = r" Its place among the entries (Kotlin's `ordinal`)."]
    pub fn ordinal(self) -> i32 {
        self as i32
    }
    #[doc = r" The entries in order (Kotlin's `entries`)."]
    pub fn entries() -> ::std::vec::Vec<Tier> {
        ::std::vec![Tier::FREE, Tier::PAID]
    }
    #[doc = r" The entries in order (Kotlin's `values()`)."]
    pub fn values() -> ::std::vec::Vec<Tier> {
        ::std::vec![Tier::FREE, Tier::PAID]
    }
    #[doc = r" The entry of a name (Kotlin's `valueOf`: an IllegalArgumentException for another name)."]
    #[track_caller]
    pub fn value_of(value: impl ::core::convert::Into<::std::string::String>) -> Tier {
        let value: ::std::string::String = value.into();
        match value.as_str() {
            "FREE" => Tier::FREE,
            "PAID" => Tier::PAID,
            _ => ::kompoz::runtime::kt::panic_kt(
                "IllegalArgumentException",
                &::std::format!("{}{}", "No enum constant Tier.", value),
            ),
        }
    }
    pub fn price(self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(match self {
            Tier::FREE => 0,
            Tier::PAID => 5,
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Tier {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Tier {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Tier {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&self.name());
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Tier {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&self.name())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Tier {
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
pub trait EventOpen: ::kompoz::runtime::kt::KtObject {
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
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinSerializable)]
#[serial_name("golden.Event")]
pub enum Event {
    #[serial_name("golden.Event.Click")]
    Click(EventClick),
    #[serial_name("golden.Event.Close")]
    Close(EventClose),
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<EventClick> for Event {
    fn from(value: EventClick) -> Event {
        Event::Click(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<EventClick> for Event {
    fn kt_as_safe(&self) -> ::core::option::Option<EventClick> {
        match self {
            Event::Click(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<EventClick> for Event {
    fn eq(&self, other: &EventClick) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Event::Click(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Event> for EventClick {
    fn eq(&self, other: &Event) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<EventClose> for Event {
    fn from(value: EventClose) -> Event {
        Event::Close(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<EventClose> for Event {
    fn kt_as_safe(&self) -> ::core::option::Option<EventClose> {
        match self {
            Event::Close(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<EventClose> for Event {
    fn eq(&self, other: &EventClose) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Event::Close(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Event> for EventClose {
    fn eq(&self, other: &Event) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Event {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        match self {
            Event::Click(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
            Event::Close(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Event {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Event {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventOpen for Event {
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self)
            || match self {
                Event::Click(v) => EventOpen::__kz_eq(v, other),
                Event::Close(v) => EventOpen::__kz_eq(v, other),
            }
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = &to;
        match self {
            Event::Click(v) => EventOpen::__kz_cast(v, to),
            Event::Close(v) => EventOpen::__kz_cast(v, to),
        }
    }
    fn __kz_hash_code(&self) -> i32 {
        match self {
            Event::Click(v) => EventOpen::__kz_hash_code(v),
            Event::Close(v) => EventOpen::__kz_hash_code(v),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Event {
    fn descriptor() -> ::kompoz::runtime::SerialDescriptor {
        ::kompoz::runtime::SerialDescriptor::new(
            ::core::any::type_name::<Self>(),
            ::kompoz::runtime::SerialKind::Contextual,
        )
    }
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        match self {
            Event::Click(v) => ::kompoz::runtime::SavedValue::map::<&str>([
                ("type", ::kompoz::runtime::SavedValue::from("Click")),
                ("value", ::kompoz::runtime::Saveable::save(v)),
            ]),
            Event::Close(v) => ::kompoz::runtime::SavedValue::map::<&str>([
                ("type", ::kompoz::runtime::SavedValue::from("Close")),
                ("value", ::kompoz::runtime::Saveable::save(v)),
            ]),
        }
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_value = __kz_saved.get("value");
        match __kz_saved.get("type").as_str()? {
            "Click" => <EventClick as ::kompoz::runtime::Saveable>::restore(__kz_value).map(Event::Click),
            "Close" => <EventClose as ::kompoz::runtime::Saveable>::restore(__kz_value).map(Event::Close),
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Event {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(
    :: core :: clone :: Clone, :: core :: cmp :: PartialEq, :: kompoz :: __KotlinRoute, :: kompoz :: runtime :: Saveable,
)]
pub struct EventClick {
    pub x: i32,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventClick {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn EventClick(x: i32) -> EventClick {
    EventClick::__kz_new(x)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventClick {
    #[doc(hidden)]
    pub fn __kz_new(x: i32) -> EventClick {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<EventClick>(
            ::core::option::Option::Some("Click"),
            ::core::option::Option::Some("golden.Event.Click"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<EventClick>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<EventClick>(), |__kz_o| {
                EventOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<EventClick>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<EventClick>().is_some_and(|__kz_a| EventOpen::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!(types(EventClick(r)), { EventClick { x } })
    }
    pub fn x(&self) -> i32 {
        self.x
    }
    pub fn component1(&self) -> i32 {
        self.x()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl EventClick {
    pub fn copy(&self, # [default (self . x)] x: i32) -> EventClick {
        EventClick::__kz_new(x)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for EventClick {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.x, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for EventClick {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for EventClick {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for EventClick {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Click(");
        __kz_out.push_str("x=");
        (&::kompoz::runtime::kt::KtProbe(&self.x)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for EventClick {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for EventClick {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventOpen for EventClick {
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
        if to == ::core::any::TypeId::of::<Event>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(<Event as ::core::convert::From<Self>>::from(
                ::core::clone::Clone::clone(self),
            )));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Event.Click")] # [kotlin_floats] struct __KzEventClickJson { # [serial_name ("x")] __kz_0 : i32 } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for EventClick { const IS_NULLABLE : bool = < __KzEventClickJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzEventClickJson { __kz_0 : self . x () } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzEventClickJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (EventClick :: __kz_new (__kz_v . __kz_0)) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzEventClickJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzEventClose {}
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
# [saveable (object = EventClose :: __kz_object ())]
# [route (object = EventClose :: __kz_object ())]
pub struct EventClose {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventClose {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::default::Default for EventClose {
    fn default() -> Self {
        EventClose::__kz_object()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventClose {
    #[doc(hidden)]
    pub fn __kz_object() -> EventClose {
        let _ = Self::__kz_state();
        EventClose {}
    }
    #[doc(hidden)]
    fn __kz_state() -> &'static __KzEventClose {
        ::kompoz::runtime::kt::thread_local! { static __KZ_STATE : :: kompoz :: runtime :: kt :: KtSingleton < __KzEventClose > = const { :: kompoz :: runtime :: kt :: KtSingleton :: new () } ; }
        __KZ_STATE.with(|s| s.get(|| __KzEventClose {}, |_| EventClose {}.__kz_init()))
    }
    #[doc(hidden)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<EventClose>(
            ::core::option::Option::Some("Close"),
            ::core::option::Option::Some("golden.Event.Close"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<EventClose>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<EventClose>(), |__kz_o| {
                EventOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<EventClose>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<EventClose>().is_some_and(|__kz_a| EventOpen::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!({})
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl EventClose {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for EventClose {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(Self::__kz_state() as *const __KzEventClose as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for EventClose {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Event.Close",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ));
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for EventClose {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for EventClose {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl EventOpen for EventClose {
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
        if to == ::core::any::TypeId::of::<Event>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(<Event as ::core::convert::From<Self>>::from(
                ::core::clone::Clone::clone(self),
            )));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
::kompoz::__kotlin_json! { # [doc (hidden)] # [allow (non_camel_case_types , dead_code)] # [derive (:: kompoz :: json :: Serializable)] # [serial_name ("golden.Event.Close")] # [kotlin_floats] struct __KzEventCloseJson { } # [allow (non_snake_case , non_upper_case_globals , unused_parens , unused_braces , unused_mut , while_true , clippy :: all)] # [allow (dead_code)] impl :: kompoz :: json :: Serializable for EventClose { const IS_NULLABLE : bool = < __KzEventCloseJson as :: kompoz :: json :: Serializable > :: IS_NULLABLE ; fn serialize (& self , __kz_encoder : & mut :: kompoz :: json :: JsonEncoder < '_ > ,) -> :: core :: result :: Result < :: kompoz :: json :: JsonElement , :: kompoz :: json :: SerializationException > { :: kompoz :: json :: Serializable :: serialize (& __KzEventCloseJson { } , __kz_encoder) } # [allow (unused_variables)] fn deserialize (__kz_decoder : & mut :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement ,) -> :: core :: result :: Result < Self , :: kompoz :: json :: SerializationException > { let __kz_v = < __KzEventCloseJson as :: kompoz :: json :: Serializable > :: deserialize (__kz_decoder , __kz_element) ? ; :: core :: result :: Result :: Ok (EventClose :: __kz_object ()) } fn coerces (__kz_decoder : & :: kompoz :: json :: JsonDecoder < '_ > , __kz_element : & :: kompoz :: json :: JsonElement) -> bool { < __KzEventCloseJson as :: kompoz :: json :: Serializable > :: coerces (__kz_decoder , __kz_element) } } }
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct MsgBase {
    id: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MsgBase {
    #[doc(hidden)]
    pub fn __kz_empty() -> Self {
        MsgBase { id: ::kompoz::runtime::kt::KtVal::new() }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
pub trait MsgOpen: ::kompoz::runtime::kt::KtObject {
    #[doc(hidden)]
    fn __kz_msg(&self) -> &MsgBase;
    fn id(&self) -> i32 {
        self.__kz_msg().id.get()
    }
    #[doc(hidden)]
    fn __kz_msg_init(&self, id: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            self.__kz_msg().id.init(id);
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
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub enum Msg {
    Note(Note),
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::convert::From<Note> for Msg {
    fn from(value: Note) -> Msg {
        Msg::Note(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtAs<Note> for Msg {
    fn kt_as_safe(&self) -> ::core::option::Option<Note> {
        match self {
            Msg::Note(v) => ::core::option::Option::Some(::core::clone::Clone::clone(v)),
            #[allow(unreachable_patterns)]
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Note> for Msg {
    fn eq(&self, other: &Note) -> bool {
        #[allow(unreachable_patterns)]
        match self {
            Msg::Note(v) => v == other,
            _ => false,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq<Msg> for Note {
    fn eq(&self, other: &Msg) -> bool {
        other == self
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Msg {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        match self {
            Msg::Note(v) => ::kompoz::runtime::kt::KtToString::kt_write(v, __kz_out),
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Msg {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Msg {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MsgOpen for Msg {
    fn __kz_msg(&self) -> &MsgBase {
        match self {
            Msg::Note(v) => MsgOpen::__kz_msg(v),
        }
    }
    fn id(&self) -> i32 {
        match self {
            Msg::Note(v) => MsgOpen::id(v),
        }
    }
    fn __kz_eq(&self, other: &dyn ::core::any::Any) -> bool {
        other.downcast_ref::<Self>().is_some_and(|o| o == self)
            || match self {
                Msg::Note(v) => MsgOpen::__kz_eq(v, other),
            }
    }
    fn __kz_write(&self, __kz_out: &mut ::std::string::String) {
        ::kompoz::runtime::kt::KtToString::kt_write(self, __kz_out)
    }
    fn __kz_cast(&self, to: ::core::any::TypeId) -> ::core::option::Option<::std::boxed::Box<dyn ::core::any::Any>> {
        let _ = &to;
        match self {
            Msg::Note(v) => MsgOpen::__kz_cast(v, to),
        }
    }
    fn __kz_hash_code(&self) -> i32 {
        match self {
            Msg::Note(v) => MsgOpen::__kz_hash_code(v),
        }
    }
    fn __kz_msg_init(&self, _: i32) {}
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::Saveable for Msg {
    fn descriptor() -> ::kompoz::runtime::SerialDescriptor {
        ::kompoz::runtime::SerialDescriptor::new(
            ::core::any::type_name::<Self>(),
            ::kompoz::runtime::SerialKind::Contextual,
        )
    }
    fn save(&self) -> ::kompoz::runtime::SavedValue {
        match self {
            Msg::Note(v) => ::kompoz::runtime::SavedValue::map::<&str>([
                ("type", ::kompoz::runtime::SavedValue::from("Note")),
                ("value", ::kompoz::runtime::Saveable::save(v)),
            ]),
        }
    }
    #[allow(unused_variables, clippy::question_mark)]
    fn restore(__kz_saved: &::kompoz::runtime::SavedValue) -> ::core::option::Option<Self> {
        let __kz_value = __kz_saved.get("value");
        match __kz_saved.get("type").as_str()? {
            "Note" => <Note as ::kompoz::runtime::Saveable>::restore(__kz_value).map(Msg::Note),
            _ => ::core::option::Option::None,
        }
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Msg {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: kompoz :: runtime :: Saveable)]
pub struct Note {
    pub text: ::std::string::String,
    # [saveable (skip , default = :: std :: rc :: Rc :: new (MsgBase :: __kz_empty ()))]
    #[doc(hidden)]
    pub __kz_super: ::std::rc::Rc<MsgBase>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Note {
    #[allow(dead_code)]
    pub fn serializer() -> ::kompoz::runtime::Saver<Self> {
        ::kompoz::runtime::serializer::<Self>()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Note(text: impl ::core::convert::Into<::std::string::String>) -> Note {
    let text: ::std::string::String = ::core::convert::Into::into(text);
    Note::__kz_new(text)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Note {
    #[doc(hidden)]
    pub fn __kz_new(text: ::std::string::String) -> Note {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Note>(
            ::core::option::Option::Some("Note"),
            ::core::option::Option::Some("golden.Note"),
        );
        ::kompoz::runtime::kt::kt_object_casts::<Note>(|__kz_o, __kz_to| {
            ::core::option::Option::and_then(__kz_o.downcast_ref::<Note>(), |__kz_o| {
                MsgOpen::__kz_cast(__kz_o, __kz_to)
            })
        });
        ::kompoz::runtime::kt::kt_object_class::<Note>(::core::option::Option::Some(|__kz_a, __kz_b| {
            __kz_a.downcast_ref::<Note>().is_some_and(|__kz_a| MsgOpen::__kz_eq(__kz_a, __kz_b))
        }));
        ::kompoz::runtime::named_args!(types(Note(r)), {
            let __kz_v = Note {
                text: ::core::clone::Clone::clone(&text),
                __kz_super: ::std::rc::Rc::new(MsgBase::__kz_empty()),
            };
            MsgOpen::__kz_msg_init(&__kz_v, 1);
            __kz_v
        })
    }
    pub fn text(&self) -> ::std::string::String {
        ::core::clone::Clone::clone(&self.text)
    }
    pub fn component1(&self) -> ::std::string::String {
        self.text()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Note {
    pub fn copy(
        &self,
        # [default (:: core :: clone :: Clone :: clone (& self . text))] text: ::std::string::String,
    ) -> Note {
        Note::__kz_new(text)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Note {
    fn eq(&self, other: &Self) -> bool {
        true && self.text == other.text
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Note {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.text, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Note {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Note {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Note {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Note(");
        __kz_out.push_str("text=");
        (&::kompoz::runtime::kt::KtProbe(&self.text)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Note {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Note {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MsgOpen for Note {
    fn __kz_msg(&self) -> &MsgBase {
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
        if to == ::core::any::TypeId::of::<Msg>() {
            return ::core::option::Option::Some(::std::boxed::Box::new(<Msg as ::core::convert::From<Self>>::from(
                ::core::clone::Clone::clone(self),
            )));
        }
        if to == ::core::any::TypeId::of::<::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>>() {
            let o: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject> =
                ::std::rc::Rc::new(::core::clone::Clone::clone(self));
            return ::core::option::Option::Some(::std::boxed::Box::new(o));
        }
        ::core::option::Option::None
    }
}
