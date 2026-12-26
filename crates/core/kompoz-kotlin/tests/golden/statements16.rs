#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzCell {
    n: ::kompoz::runtime::kt::KtVar<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Cell {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzCell>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Cell(n: i32) -> Cell {
    Cell::__kz_new(n)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Cell {
    #[doc(hidden)]
    pub fn __kz_new(n: i32) -> Cell {
        ::kompoz::runtime::kt::kt_class_named::<Cell>(
            ::core::option::Option::Some("Cell"),
            ::core::option::Option::Some("Cell"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Cell>(::core::option::Option::None);
        let __kz_this = Cell { __kz_this: ::std::rc::Rc::new(__KzCell { n: ::kompoz::runtime::kt::KtVar::new() }) };
        __kz_this.__kz_init(n);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, n: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.n.set(n);
        ::kompoz::runtime::named_args!({})
    }
    pub fn n(&self) -> i32 {
        self.__kz_this.n.get()
    }
    pub fn set_n(&self, value: i32) {
        self.__kz_this.n.set(value)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Cell {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Cell {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Cell {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Cell {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Cell {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Cell",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Cell {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Cell {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone, :: core :: cmp :: PartialEq)]
pub struct Point {
    pub x: ::kompoz::runtime::kt::KtShared<i32>,
    pub y: ::kompoz::runtime::kt::KtShared<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Point(x: i32, y: i32) -> Point {
    Point::__kz_new(x, y)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Point {
    #[doc(hidden)]
    pub fn __kz_new(x: i32, y: i32) -> Point {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::kt::kt_class_named::<Point>(
            ::core::option::Option::Some("Point"),
            ::core::option::Option::Some("Point"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Point>(::core::option::Option::None);
        ::kompoz::runtime::named_args!(types(Point(rr)), {
            Point { x: ::kompoz::runtime::kt::KtShared::new(x), y: ::kompoz::runtime::kt::KtShared::new(y) }
        })
    }
    pub fn x(&self) -> i32 {
        self.x.get()
    }
    pub fn set_x(&self, value: i32) {
        self.x.set(value)
    }
    pub fn y(&self) -> i32 {
        self.y.get()
    }
    pub fn set_y(&self, value: i32) {
        self.y.set(value)
    }
    pub fn component1(&self) -> i32 {
        self.x()
    }
    pub fn component2(&self) -> i32 {
        self.y()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl Point {
    pub fn copy(&self, # [default (self . x . get ())] x: i32, # [default (self . y . get ())] y: i32) -> Point {
        Point::__kz_new(x, y)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Point {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::hash::Hash::hash(&self.x, state);
        ::core::hash::Hash::hash(&self.y, state);
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Point {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Point {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::hash_code_of(self)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Point {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::{KtViaDisplay as _, KtViaToString as _};
        __kz_out.push_str("Point(");
        __kz_out.push_str("x=");
        (&::kompoz::runtime::kt::KtProbe(&self.x)).kt_write_probe(__kz_out);
        __kz_out.push_str(", y=");
        (&::kompoz::runtime::kt::KtProbe(&self.y)).kt_write_probe(__kz_out);
        __kz_out.push(')');
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Point {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Point {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn safe_calls(
    c: impl ::core::convert::Into<::core::option::Option<Cell>>,
    p: impl ::core::convert::Into<::core::option::Option<Point>>,
) -> ::core::option::Option<i32> {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let c: ::core::option::Option<Cell> = ::core::convert::Into::into(c);
    let p: ::core::option::Option<Point> = ::core::convert::Into::into(p);
    ::kompoz::runtime::named_args!({
        if let ::core::option::Option::Some(__kz_safe1) = &c {
            __kz_safe1.set_n(1);
        };
        if let ::core::option::Option::Some(__kz_safe2) = &c {
            {
                let __kz_o3 = &__kz_safe2;
                __kz_o3.set_n(__kz_o3.n() + 2);
            }
        };
        if let ::core::option::Option::Some(__kz_safe4) = &c {
            {
                let __kz_o = &__kz_safe4;
                __kz_o.set_n(::kompoz::runtime::kt::KtInc::inc(__kz_o.n()))
            }
        };
        if let ::core::option::Option::Some(__kz_safe5) = &p {
            __kz_safe5.set_x(3);
        };
        let mut k = 0;
        k = 4;
        k += 1;
        return match &c {
            ::core::option::Option::Some(__kz_safe6) => ::core::option::Option::Some({
                let __kz_old = __kz_safe6.n();
                let __kz_step = ::kompoz::runtime::kt::KtInc::dec(::core::clone::Clone::clone(&__kz_old));
                __kz_safe6.set_n(__kz_step);
                __kz_old
            }),
            ::core::option::Option::None => ::core::option::Option::None,
        };
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(non_camel_case_types)]
pub trait FnAtZeroExt {
    fn at_zero(&self) -> i32;
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
impl<__KzF: ?::core::marker::Sized + ::core::ops::Fn(i32) -> i32> FnAtZeroExt for __KzF {
    fn at_zero(&self) -> i32 {
        #[allow(unused_variables)]
        let __kz_recv = self;
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ (__kz_recv)(0) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn locals(f: impl ::core::ops::Fn(i32) -> i32 + 'static) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let sum: ::std::rc::Rc<dyn ::core::ops::Fn(::std::vec::Vec<i32>) -> i32> = ::std::rc::Rc::new({
            move |xs: ::std::vec::Vec<i32>| -> i32 {
                #[allow(unused_imports)]
                use ::kompoz::runtime::kt::ext::*;
                ::kompoz::runtime::named_args!({ ::kompoz::runtime::kt::KtList::sum(&xs) })
            }
        });
        let minus2: ::std::rc::Rc<dyn ::core::ops::Fn(i32, i32) -> i32> = ::std::rc::Rc::new({
            move |__kz_recv: i32, o: i32| -> i32 {
                #[allow(unused_imports)]
                use ::kompoz::runtime::kt::ext::*;
                ::kompoz::runtime::named_args!({ __kz_recv - o * 2 })
            }
        });
        return sum({
            let mut __kz_va7 = ::std::vec::Vec::new();
            __kz_va7.push(1);
            __kz_va7.push(2);
            __kz_va7.push(3);
            __kz_va7
        }) + (minus2((5 as i32), 1))
            + f.at_zero();
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn in_loop(xs: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<i32>>) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let xs: ::kompoz::runtime::kt::ListView<i32> = ::core::convert::Into::into(xs);
    ::kompoz::runtime::named_args!(types(InLoopTwice(r)), {
        let mut total = 0;
        for x in ::kompoz::runtime::kt::KtIterable::kt_iter(&xs) {
            total += InLoopTwice(x).v() * 2;
        }
        return total;
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzInLoopTwice {
    v: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct InLoopTwice {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzInLoopTwice>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn InLoopTwice(v: i32) -> InLoopTwice {
    InLoopTwice::__kz_new(v)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl InLoopTwice {
    #[doc(hidden)]
    pub(crate) fn __kz_new(v: i32) -> InLoopTwice {
        ::kompoz::runtime::kt::kt_class_named::<InLoopTwice>(
            ::core::option::Option::Some("Twice"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_class::<InLoopTwice>(::core::option::Option::None);
        let __kz_this =
            InLoopTwice { __kz_this: ::std::rc::Rc::new(__KzInLoopTwice { v: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(v);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, v: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.v.init(v);
        ::kompoz::runtime::named_args!({})
    }
    pub fn v(&self) -> i32 {
        self.__kz_this.v.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl InLoopTwice {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for InLoopTwice {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for InLoopTwice {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for InLoopTwice {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for InLoopTwice {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for InLoopTwice {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Twice",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for InLoopTwice {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for InLoopTwice {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub struct __KzMaker {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub struct Maker {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMaker>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub fn Maker() -> Maker {
    Maker::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl Maker {
    #[doc(hidden)]
    pub fn __kz_new() -> Maker {
        ::kompoz::runtime::kt::kt_class_named::<Maker>(
            ::core::option::Option::Some("Maker"),
            ::core::option::Option::Some("Maker"),
        );
        ::kompoz::runtime::kt::kt_object_class::<Maker>(::core::option::Option::None);
        let __kz_this = Maker { __kz_this: ::std::rc::Rc::new(__KzMaker {}) };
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
impl Maker {
    pub fn make(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!(types(MakeLocal(r)), {
            return MakeLocal(1).a();
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for Maker {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for Maker {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for Maker {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for Maker {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for Maker {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Maker",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for Maker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for Maker {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzMakeLocal {
    a: ::kompoz::runtime::kt::KtVal<i32>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct MakeLocal {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzMakeLocal>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn MakeLocal(a: i32) -> MakeLocal {
    MakeLocal::__kz_new(a)
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl MakeLocal {
    #[doc(hidden)]
    pub(crate) fn __kz_new(a: i32) -> MakeLocal {
        ::kompoz::runtime::kt::kt_class_named::<MakeLocal>(
            ::core::option::Option::Some("Local"),
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_class::<MakeLocal>(::core::option::Option::None);
        let __kz_this =
            MakeLocal { __kz_this: ::std::rc::Rc::new(__KzMakeLocal { a: ::kompoz::runtime::kt::KtVal::new() }) };
        __kz_this.__kz_init(a);
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self, a: i32) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        self.__kz_this.a.init(a);
        ::kompoz::runtime::named_args!({})
    }
    pub fn a(&self) -> i32 {
        self.__kz_this.a.get()
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl MakeLocal {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for MakeLocal {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for MakeLocal {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for MakeLocal {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for MakeLocal {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for MakeLocal {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Local",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for MakeLocal {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for MakeLocal {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn same_class(
    a: ::std::rc::Rc<dyn ::kompoz::runtime::kt::KtObject>,
    b: impl ::core::convert::Into<::std::string::String>,
) -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let b: ::std::string::String = ::core::convert::Into::into(b);
    :: kompoz :: runtime :: named_args ! ({ { KClass :: of_value (& * a) } == { KClass :: of_value (& b) } && { KClass :: of_value (& b) } == KClass :: of_type :: < :: std :: string :: String > () })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait I32ThenExt)]
impl i32 {
    fn then(self, block: impl ::core::ops::Fn(i32) -> i32) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ block(self) })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[doc(hidden)]
# [:: kompoz :: runtime :: named (pub trait I32ThenAsyncExt)]
impl i32 {
    #[allow(async_fn_in_trait)]
    async fn then_async(self, mut block: impl ::core::ops::AsyncFnMut(i32) -> i32) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ block(self).await })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn jumps(xs: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<i32>>) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let xs: ::kompoz::runtime::kt::ListView<i32> = ::core::convert::Into::into(xs);
    ::kompoz::runtime::named_args!({
        {
            let __kz_leave55_5 = ::kompoz::runtime::kt::Leave::new();
            match ::kompoz::runtime::kt::leaving(&__kz_leave55_5, || {
                ::kompoz::runtime::kt::KtList::for_each(&xs, |it| {
                    if it < 0 {
                        ::kompoz::runtime::kt::leave(&__kz_leave55_5, ::kompoz::runtime::kt::Jump::Return(it));
                    }
                })
            }) {
                ::core::result::Result::Ok(__kz_v) => __kz_v,
                ::core::result::Result::Err(__kz_j) => match __kz_j {
                    ::kompoz::runtime::kt::Jump::Return(__kz_x) => return __kz_x,
                    #[allow(unreachable_patterns)]
                    _ => ::core::unreachable!(),
                },
            }
        };
        return {
            let __kz_leave56_12 = ::kompoz::runtime::kt::Leave::new();
            match ::kompoz::runtime::kt::leaving(&__kz_leave56_12, || {
                (1 as i32).then(|it| {
                    if it > 0 {
                        ::kompoz::runtime::kt::leave(&__kz_leave56_12, ::kompoz::runtime::kt::Jump::Return(0));
                    }
                    it
                })
            }) {
                ::core::result::Result::Ok(__kz_v) => __kz_v,
                ::core::result::Result::Err(__kz_j) => match __kz_j {
                    ::kompoz::runtime::kt::Jump::Return(__kz_x) => return __kz_x,
                    #[allow(unreachable_patterns)]
                    _ => ::core::unreachable!(),
                },
            }
        };
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait I32TimesDoExt)]
impl i32 {
    fn times_do(self, block: impl ::core::ops::Fn(i32)) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            for i in ::kompoz::runtime::kt::until(0, self) {
                block(i);
            }
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[doc(hidden)]
# [:: kompoz :: runtime :: named (pub trait I32TimesDoAsyncExt)]
impl i32 {
    #[allow(async_fn_in_trait)]
    async fn times_do_async(self, mut block: impl ::core::ops::AsyncFnMut(i32)) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({
            for i in ::kompoz::runtime::kt::until(0, self) {
                block(i).await;
            }
        })
    }
}
// error 65:1: a destructuring declaration is only allowed for local variables (Kotlin's rule)
// error 68:5: a destructuring declaration needs its value (Kotlin's rule): `val (a, b) = value`
// error 69:9: a local variable can't be an extension property (Kotlin's rule): declare it at the top level, or write a local function
// error 70:5: a type alias can't be local (Kotlin's rule): declare it at the top level
// error 71:5: `break` is only allowed inside a loop (Kotlin's rule)
// error 72:13: `super` is not an expression (Kotlin's rule): it is only written before a member, `super.name` or `super.f()` (`super<Base>.f()`)
// error 73:5: this can't be assigned (Kotlin's rule): a variable, a property or an element (`a[i]`) can
