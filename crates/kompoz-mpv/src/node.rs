//! mpv's values ([`MpvNode`]: libmpv's `mpv_node`), what its properties hold and its commands take and give back,
//! and their conversions to and from libmpv's C trees.

use crate::ffi::{self, mpv_byte_array, mpv_node, mpv_node_list, mpv_node_u};
use std::ffi::{CStr, CString, c_char, c_int, c_void};

/// A value of mpv's (libmpv's `mpv_node`): a property's, a command's arguments and result. Its accessors read it as
/// the type asked for (`as_double` of an `Int64` gives the number), none where it isn't that.
///
/// Kotlin: `MpvNode`
#[derive(Clone, Debug, PartialEq, Default)]
pub enum MpvNode {
    /// No value (a property not available now: `duration` before a file is loaded).
    ///
    /// Kotlin: `MpvNode.None`
    #[default]
    None,
    /// Kotlin: `MpvNode.String(value: String)`
    String(String),
    /// Kotlin: `MpvNode.Flag(value: Boolean)`
    Flag(bool),
    /// Kotlin: `MpvNode.Int64(value: Long)`
    Int64(i64),
    /// Kotlin: `MpvNode.Double(value: Double)`
    Double(f64),
    /// Kotlin: `MpvNode.Array(value: List<MpvNode>)`
    Array(Vec<MpvNode>),
    /// A map, its keys in mpv's order.
    ///
    /// Kotlin: `MpvNode.Map(value: List<Pair<String, MpvNode>>)`
    Map(Vec<(String, MpvNode)>),
    /// Kotlin: `MpvNode.ByteArray(value: ByteArray)`
    ByteArray(Vec<u8>),
}

impl MpvNode {
    /// Whether it holds no value.
    ///
    /// Kotlin: `isNone`
    pub fn is_none(&self) -> bool {
        matches!(self, MpvNode::None)
    }

    /// It as a number (an `Int64` or a `Double`; a string mpv would read as one), none otherwise.
    pub fn as_double(&self) -> Option<f64> {
        match self {
            MpvNode::Double(v) => Some(*v),
            MpvNode::Int64(v) => Some(*v as f64),
            MpvNode::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    /// It as a whole number (an `Int64`, a `Double` without a fraction, a string of one), none otherwise.
    ///
    /// Kotlin: `asLong()`
    pub fn as_int64(&self) -> Option<i64> {
        match self {
            MpvNode::Int64(v) => Some(*v),
            MpvNode::Double(v) if v.fract() == 0.0 && v.is_finite() => Some(*v as i64),
            MpvNode::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    /// It as a flag (`yes`/`no` strings as mpv writes them too), none otherwise.
    ///
    /// Kotlin: `asBoolean()`
    pub fn as_flag(&self) -> Option<bool> {
        match self {
            MpvNode::Flag(v) => Some(*v),
            MpvNode::String(s) if s == "yes" => Some(true),
            MpvNode::String(s) if s == "no" => Some(false),
            _ => None,
        }
    }

    /// It as a string (a `String`'s; none for the other kinds — [`to_mpv_string`](Self::to_mpv_string) writes any).
    pub fn as_str(&self) -> Option<&str> {
        match self {
            MpvNode::String(s) => Some(s),
            _ => None,
        }
    }

    /// Its items, if an array.
    ///
    /// Kotlin: `asList()`
    pub fn as_array(&self) -> Option<&[MpvNode]> {
        match self {
            MpvNode::Array(items) => Some(items),
            _ => None,
        }
    }

    /// A map's value of `key` (none: not a map, or no such key).
    pub fn get(&self, key: &str) -> Option<&MpvNode> {
        match self {
            MpvNode::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// It written as mpv writes a value on its command line (`yes`, `1.5`, `[a,b]`): what `set_property_string`
    /// takes.
    pub fn to_mpv_string(&self) -> String {
        match self {
            MpvNode::None => String::new(),
            MpvNode::String(s) => s.clone(),
            MpvNode::Flag(v) => if *v { "yes" } else { "no" }.to_string(),
            MpvNode::Int64(v) => v.to_string(),
            MpvNode::Double(v) => v.to_string(),
            MpvNode::Array(items) => items.iter().map(MpvNode::to_mpv_string).collect::<Vec<_>>().join(","),
            MpvNode::Map(entries) => {
                entries.iter().map(|(k, v)| format!("{k}={}", v.to_mpv_string())).collect::<Vec<_>>().join(",")
            }
            MpvNode::ByteArray(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }
}

impl std::fmt::Display for MpvNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_mpv_string())
    }
}

impl From<&str> for MpvNode {
    fn from(v: &str) -> Self {
        MpvNode::String(v.to_string())
    }
}
impl From<String> for MpvNode {
    fn from(v: String) -> Self {
        MpvNode::String(v)
    }
}
impl From<bool> for MpvNode {
    fn from(v: bool) -> Self {
        MpvNode::Flag(v)
    }
}
impl From<i64> for MpvNode {
    fn from(v: i64) -> Self {
        MpvNode::Int64(v)
    }
}
impl From<i32> for MpvNode {
    fn from(v: i32) -> Self {
        MpvNode::Int64(v.into())
    }
}
impl From<f64> for MpvNode {
    fn from(v: f64) -> Self {
        MpvNode::Double(v)
    }
}
impl From<f32> for MpvNode {
    fn from(v: f32) -> Self {
        MpvNode::Double(v.into())
    }
}
impl<T: Into<MpvNode>> From<Vec<T>> for MpvNode {
    fn from(v: Vec<T>) -> Self {
        MpvNode::Array(v.into_iter().map(Into::into).collect())
    }
}

// ---- To C -----------------------------------------------------------------------------------------------------------

/// A C tree of a node (`mpv_node`), what it points to owned here until it is dropped (libmpv copies what it is
/// given).
#[allow(clippy::vec_box)] // (boxed: C points at them, where a Vec's growing would move them)
pub(crate) struct CNode {
    pub root: mpv_node,
    strings: Vec<CString>,
    lists: Vec<Box<mpv_node_list>>,
    values: Vec<Vec<mpv_node>>,
    keys: Vec<Vec<*mut c_char>>,
    arrays: Vec<Box<mpv_byte_array>>,
    bytes: Vec<Vec<u8>>,
}

impl CNode {
    /// The C tree of `node` (a NUL inside one of its strings: an error naming it).
    pub(crate) fn new(node: &MpvNode) -> Result<CNode, String> {
        let mut c = CNode {
            root: mpv_node::NONE,
            strings: Vec::new(),
            lists: Vec::new(),
            values: Vec::new(),
            keys: Vec::new(),
            arrays: Vec::new(),
            bytes: Vec::new(),
        };
        c.root = c.build(node)?;
        Ok(c)
    }

    fn string(&mut self, s: &str) -> Result<*mut c_char, String> {
        let c = CString::new(s).map_err(|_| format!("a NUL inside {s:?}"))?;
        let p = c.as_ptr() as *mut c_char;
        self.strings.push(c);
        Ok(p)
    }

    fn build(&mut self, node: &MpvNode) -> Result<mpv_node, String> {
        Ok(match node {
            MpvNode::None => mpv_node::NONE,
            MpvNode::String(s) => {
                mpv_node { u: mpv_node_u { string: self.string(s)? }, format: ffi::MPV_FORMAT_STRING }
            }
            MpvNode::Flag(v) => mpv_node { u: mpv_node_u { flag: c_int::from(*v) }, format: ffi::MPV_FORMAT_FLAG },
            MpvNode::Int64(v) => mpv_node { u: mpv_node_u { int64: *v }, format: ffi::MPV_FORMAT_INT64 },
            MpvNode::Double(v) => mpv_node { u: mpv_node_u { double_: *v }, format: ffi::MPV_FORMAT_DOUBLE },
            MpvNode::Array(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.build(item)?);
                }
                self.list(values, None, ffi::MPV_FORMAT_NODE_ARRAY)
            }
            MpvNode::Map(entries) => {
                let mut values = Vec::with_capacity(entries.len());
                let mut keys = Vec::with_capacity(entries.len());
                for (k, v) in entries {
                    keys.push(self.string(k)?);
                    values.push(self.build(v)?);
                }
                self.list(values, Some(keys), ffi::MPV_FORMAT_NODE_MAP)
            }
            MpvNode::ByteArray(data) => {
                let mut data = data.clone();
                let mut array = Box::new(mpv_byte_array { data: data.as_mut_ptr().cast(), size: data.len() });
                let p: *mut mpv_byte_array = &mut *array;
                self.bytes.push(data);
                self.arrays.push(array);
                mpv_node { u: mpv_node_u { ba: p }, format: ffi::MPV_FORMAT_BYTE_ARRAY }
            }
        })
    }

    /// A list node of `values` (and `keys`, a map's): their buffers kept (their heap memory doesn't move as the
    /// vectors holding them grow).
    fn list(&mut self, mut values: Vec<mpv_node>, keys: Option<Vec<*mut c_char>>, format: c_int) -> mpv_node {
        let num = values.len() as c_int;
        let values_ptr = values.as_mut_ptr();
        self.values.push(values);
        let keys_ptr = match keys {
            Some(mut keys) => {
                let p = keys.as_mut_ptr();
                self.keys.push(keys);
                p
            }
            None => std::ptr::null_mut(),
        };
        let mut list = Box::new(mpv_node_list { num, values: values_ptr, keys: keys_ptr });
        let p: *mut mpv_node_list = &mut *list;
        self.lists.push(list);
        mpv_node { u: mpv_node_u { list: p }, format }
    }
}

// ---- From C ---------------------------------------------------------------------------------------------------------

/// A string of libmpv's (UTF-8; lossily where it isn't), empty for a null.
///
/// # Safety
/// `p` null or a NUL-terminated string alive for the call.
pub(crate) unsafe fn string_of(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: as the caller says.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// The node a C tree holds (copied out).
///
/// # Safety
/// `node` a valid `mpv_node` tree, alive for the call.
pub(crate) unsafe fn node_of(node: &mpv_node) -> MpvNode {
    // SAFETY (each arm): the union's member the format says is valid, as client.h defines it; lists of `num` items.
    unsafe {
        match node.format {
            ffi::MPV_FORMAT_STRING | ffi::MPV_FORMAT_OSD_STRING => MpvNode::String(string_of(node.u.string)),
            ffi::MPV_FORMAT_FLAG => MpvNode::Flag(node.u.flag != 0),
            ffi::MPV_FORMAT_INT64 => MpvNode::Int64(node.u.int64),
            ffi::MPV_FORMAT_DOUBLE => MpvNode::Double(node.u.double_),
            ffi::MPV_FORMAT_NODE_ARRAY | ffi::MPV_FORMAT_NODE_MAP => {
                let list = node.u.list;
                if list.is_null() {
                    return if node.format == ffi::MPV_FORMAT_NODE_ARRAY {
                        MpvNode::Array(Vec::new())
                    } else {
                        MpvNode::Map(Vec::new())
                    };
                }
                let list = &*list;
                let n = list.num.max(0) as usize;
                let values: &[mpv_node] =
                    if n == 0 || list.values.is_null() { &[] } else { std::slice::from_raw_parts(list.values, n) };
                if node.format == ffi::MPV_FORMAT_NODE_ARRAY {
                    MpvNode::Array(values.iter().map(|v| node_of(v)).collect())
                } else {
                    let keys: &[*mut c_char] =
                        if n == 0 || list.keys.is_null() { &[] } else { std::slice::from_raw_parts(list.keys, n) };
                    MpvNode::Map(keys.iter().zip(values).map(|(k, v)| (string_of(*k), node_of(v))).collect())
                }
            }
            ffi::MPV_FORMAT_BYTE_ARRAY => {
                let ba = node.u.ba;
                if ba.is_null() || (*ba).data.is_null() {
                    return MpvNode::ByteArray(Vec::new());
                }
                MpvNode::ByteArray(std::slice::from_raw_parts((*ba).data as *const u8, (*ba).size).to_vec())
            }
            _ => MpvNode::None,
        }
    }
}

/// The value of an event's or a reply's data of `format` (an observed property's).
///
/// # Safety
/// `data` null, or pointing to a value of `format` as client.h says (a `char *` for strings, an `mpv_node` for
/// nodes), alive for the call.
pub(crate) unsafe fn value_of(format: c_int, data: *mut c_void) -> MpvNode {
    if data.is_null() {
        return MpvNode::None;
    }
    // SAFETY: as the caller says.
    unsafe {
        match format {
            ffi::MPV_FORMAT_STRING | ffi::MPV_FORMAT_OSD_STRING => {
                MpvNode::String(string_of(*(data as *const *const c_char)))
            }
            ffi::MPV_FORMAT_FLAG => MpvNode::Flag(*(data as *const c_int) != 0),
            ffi::MPV_FORMAT_INT64 => MpvNode::Int64(*(data as *const i64)),
            ffi::MPV_FORMAT_DOUBLE => MpvNode::Double(*(data as *const f64)),
            ffi::MPV_FORMAT_NODE => node_of(&*(data as *const mpv_node)),
            _ => MpvNode::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(node: MpvNode) {
        let c = CNode::new(&node).unwrap();
        // SAFETY: the tree `c` holds, alive here.
        assert_eq!(unsafe { node_of(&c.root) }, node);
    }

    #[test]
    fn nodes_go_to_c_and_back() {
        round_trip(MpvNode::None);
        round_trip(MpvNode::String("ğüş".into()));
        round_trip(MpvNode::Flag(true));
        round_trip(MpvNode::Int64(-42));
        round_trip(MpvNode::Double(1.5));
        round_trip(MpvNode::ByteArray(vec![1, 2, 3]));
        round_trip(MpvNode::Array(vec!["loadfile".into(), MpvNode::Int64(3), MpvNode::Array(Vec::new())]));
        round_trip(MpvNode::Map(vec![
            ("name".into(), "seek".into()),
            ("args".into(), MpvNode::Array(vec![MpvNode::Double(10.0), "absolute".into()])),
            ("empty".into(), MpvNode::Map(Vec::new())),
        ]));
    }

    #[test]
    fn a_nul_in_a_string_is_refused() {
        assert!(CNode::new(&MpvNode::Array(vec!["a\0b".into()])).is_err());
    }

    #[test]
    fn accessors_read_what_mpv_writes() {
        assert_eq!(MpvNode::Int64(3).as_double(), Some(3.0));
        assert_eq!(MpvNode::Double(2.0).as_int64(), Some(2));
        assert_eq!(MpvNode::Double(2.5).as_int64(), None);
        assert_eq!(MpvNode::String("yes".into()).as_flag(), Some(true));
        assert_eq!(MpvNode::String("12.5".into()).as_double(), Some(12.5));
        assert_eq!(MpvNode::Flag(false).to_mpv_string(), "no");
        let map = MpvNode::Map(vec![("w".into(), MpvNode::Int64(640))]);
        assert_eq!(map.get("w").and_then(MpvNode::as_int64), Some(640));
        assert!(map.get("h").is_none());
        assert_eq!(MpvNode::from(vec![1.5f64, 2.0]), MpvNode::Array(vec![1.5.into(), 2.0.into()]));
    }
}
