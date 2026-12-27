//! json_of!, the mutable forms and the panic-free reads (stage 20).

use crate::*;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

fn parse(text: &str) -> JsonElement {
    Json.parse_to_json_element(text)
}

// ---- json_of! ----

#[test]
fn json_of_writes_literals_objects_and_arrays() {
    assert_eq!(json_of!(null), JsonNull);
    assert_eq!(json_of!(true).to_string(), "true");
    assert_eq!(json_of!(12).to_string(), "12");
    assert_eq!(json_of!(-12).to_string(), "-12");
    assert_eq!(json_of!(1.5).to_string(), "1.5");
    assert_eq!(json_of!("a\"b").to_string(), r#""a\"b""#);
    assert_eq!(json_of!([]).to_string(), "[]");
    assert_eq!(json_of!({}).to_string(), "{}");
    assert_eq!(json_of!([1, "two", null, true, -3, 2.5]).to_string(), r#"[1,"two",null,true,-3,2.5]"#);
    assert_eq!(
        json_of!({ "a": 1, "b": "x", "c": null, "d": false, "e": -1.5 }).to_string(),
        r#"{"a":1,"b":"x","c":null,"d":false,"e":-1.5}"#
    );
}

#[test]
fn json_of_nests_and_keeps_the_order_written() {
    let e = json_of!({
        "z": { "y": [ { "x": [[], {}] }, [1, [2, [3]]] ] },
        "a": [ { "b": { "c": null } } ],
    });
    assert_eq!(e.to_string(), r#"{"z":{"y":[{"x":[[],{}]},[1,[2,[3]]]]},"a":[{"b":{"c":null}}]}"#);
    assert_eq!(e, parse(&e.to_string()));
    // A key written twice keeps its first place and its last value, as kotlinx's builder.
    assert_eq!(json_of!({ "a": 1, "b": 2, "a": 3 }).to_string(), r#"{"a":3,"b":2}"#);
}

#[test]
fn json_of_takes_trailing_commas() {
    assert_eq!(json_of!([1, 2,]).to_string(), "[1,2]");
    assert_eq!(json_of!([1, -2,]).to_string(), "[1,-2]");
    assert_eq!(json_of!({ "a": 1, }).to_string(), r#"{"a":1}"#);
    assert_eq!(json_of!({ "a": [1,], "b": { "c": -1, }, }).to_string(), r#"{"a":[1],"b":{"c":-1}}"#);
}

#[test]
fn json_of_interpolates_expressions() {
    struct Size {
        width: u32,
        height: u32,
    }
    let s = Size { width: 640, height: 480 };
    let scale = 0.5f32;
    let flag = Some(true);
    let names = vec!["a".to_string(), "b".to_string()];
    let e = json_of!({
        "width": s.width,
        "height": s.height * 2,
        "area": u64::from(s.width) * u64::from(s.height),
        "scaled": s.width as f32 * scale,
        "kind": if flag == Some(true) { "on" } else { "off" },
        "first": names[0].clone(),
        "count": names.len(),
        "names": names,
        "items": [s.width, s.height + 1, -i64::from(s.width / 320)],
        "call": format!("{}x{}", s.width, s.height),
    });
    assert_eq!(
        e.to_string(),
        r#"{"width":640,"height":960,"area":307200,"scaled":320.0,"kind":"on","first":"a","count":2,"names":["a","b"],"items":[640,481,-2],"call":"640x480"}"#
    );
}

#[test]
fn json_of_takes_every_kind_of_value() {
    let text = String::from("t");
    let borrowed: &String = &text;
    let cow: Cow<str> = String::from_utf8_lossy(b"c");
    let n: &u64 = &7;
    let none: Option<i32> = None;
    let some_text: Option<&str> = Some("s");
    let nested: Option<Vec<u8>> = Some(vec![1, 2]);
    let slice: &[i16] = &[1, 2];
    let array = [true, false];
    let element = json_of!({ "k": 1 });
    let object = element.json_object();
    let array_element = JsonArray::new([1, 2]);
    let primitive = JsonPrimitive::new("p");
    let mut hash = HashMap::new();
    hash.insert("h", 1);
    let mut tree = BTreeMap::new();
    tree.insert(String::from("b"), "2");
    tree.insert(String::from("a"), "1");
    let e = json_of!({
        "str": "s", "string": text.clone(), "borrowed": borrowed, "cow": cow, "char": 'c', "ref": n,
        "i8": -1i8, "u128": u128::MAX, "isize": -2isize, "f32": 0.1f32, "f64": 1e10,
        "none": none, "some": some_text, "nested": nested, "slice": slice, "array": array,
        "element_ref": &element, "element": element, "object": object, "array_element": array_element,
        "primitive": primitive, "hash": hash, "tree": tree, "unit": (),
    });
    assert_eq!(
        e.to_string(),
        concat!(
            r#"{"str":"s","string":"t","borrowed":"t","cow":"c","char":"c","ref":7,"#,
            r#""i8":-1,"u128":340282366920938463463374607431768211455,"isize":-2,"f32":0.1,"f64":1.0E10,"#,
            r#""none":null,"some":"s","nested":[1,2],"slice":[1,2],"array":[true,false],"#,
            r#""element_ref":{"k":1},"element":{"k":1},"object":{"k":1},"array_element":[1,2],"#,
            r#""primitive":"p","hash":{"h":1},"tree":{"a":"1","b":"2"},"unit":null}"#
        )
    );
}

#[test]
fn json_of_computes_keys() {
    let key = "dynamic";
    let owned = String::from("owned");
    let i = 3;
    struct Field {
        name: &'static str,
    }
    let f = Field { name: "field" };
    let e = json_of!({
        key: 1,
        owned: 2,
        &owned: 3,
        format!("k{i}"): 4,
        f.name: 5,
        (f.name.to_uppercase()): 6,
        Cow::Borrowed("cow"): [7],
    });
    assert_eq!(e.to_string(), r#"{"dynamic":1,"owned":3,"k3":4,"field":5,"FIELD":6,"cow":[7]}"#);
}

#[test]
fn json_of_builds_what_kotlinxs_builders_build() {
    let id = 7;
    let e = json_of!({
        "id": id,
        "method": "devices.list",
        "params": { "online": true },
        "fields": ["name", "address"],
    });
    let built = build_json_object(|o| {
        o.put("id", id);
        o.put("method", "devices.list");
        o.put_json_object("params", |p| {
            p.put("online", true);
        });
        o.put_json_array("fields", |a| {
            a.add("name");
            a.add("address");
        });
    });
    assert_eq!(e, JsonElement::from(built.clone()));
    assert_eq!(e.to_string(), built.to_string());
    assert_eq!(
        json_of!([1, "a"]),
        JsonElement::from(build_json_array(|a| {
            a.add(1);
            a.add("a");
        }))
    );
}

#[test]
fn a_long_literal_stays_within_the_macros_recursion() {
    // Every member's key and value one token: a step per member; elements of one token: no step per element.
    let e = json_of!({
        "a0": 0, "a1": 1, "a2": 2, "a3": 3, "a4": 4, "a5": 5, "a6": 6, "a7": 7, "a8": 8, "a9": 9,
        "b0": 0, "b1": 1, "b2": 2, "b3": 3, "b4": 4, "b5": 5, "b6": 6, "b7": 7, "b8": 8, "b9": 9,
        "c0": 0, "c1": 1, "c2": 2, "c3": 3, "c4": 4, "c5": 5, "c6": 6, "c7": 7, "c8": 8, "c9": 9,
        "d0": 0, "d1": 1, "d2": 2, "d3": 3, "d4": 4, "d5": 5, "d6": 6, "d7": 7, "d8": 8, "d9": 9,
        "list": [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9,
                 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    });
    assert_eq!(e.json_object().len(), 41);
    assert_eq!(e["list"].as_array().map(|a| a.len()), Some(60));
}

// ---- Conversions ----

#[test]
fn rust_values_become_elements() {
    assert_eq!(JsonElement::from(vec![1, 2]).to_string(), "[1,2]");
    assert_eq!(JsonElement::from(&vec![Some("a"), None][..]).to_string(), r#"["a",null]"#);
    assert_eq!(JsonElement::from(Some(Some(3))).to_string(), "3");
    assert_eq!(JsonElement::from(None::<JsonObject>), JsonNull);
    assert_eq!(JsonElement::from(&&"x").to_string(), r#""x""#);
    assert_eq!(JsonPrimitive::from(&String::from("s")).to_string(), r#""s""#);
    assert_eq!(JsonPrimitive::from(Some(1u8)).to_string(), "1");
    assert_eq!(JsonPrimitive::from(None::<&str>), JsonPrimitive::NULL);
    assert_eq!(JsonPrimitive::from(Cow::Borrowed("c")).content(), "c");
    assert_eq!(JsonArray::from(vec!["a"]).to_string(), r#"["a"]"#);
    let tree: BTreeMap<&str, Vec<i32>> = [("b", vec![2]), ("a", vec![])].into();
    assert_eq!(JsonObject::from(tree).to_string(), r#"{"a":[],"b":[2]}"#);
}

// ---- Mutation ----

#[test]
fn an_object_is_changed_through_its_mutable_map() {
    let object = parse(r#"{"a":1,"b":2,"c":3}"#).json_object();
    let mut m = object.to_mutable_map();
    assert_eq!(m.put("b", "two"), Some(json_of!(2)));
    assert_eq!(m.put("d", [4]), None);
    assert_eq!(m.remove("a"), Some(json_of!(1)));
    assert_eq!(m.remove("missing"), None);
    m["e"] = json_of!({ "f": null });
    m["c"] = 30.into();
    if let Some(d) = m.get_mut("d") {
        *d = json_of!("four");
    }
    assert_eq!(m.get("c"), Some(&json_of!(30)));
    assert!(m.contains_key("e") && !m.contains_key("a"));
    assert_eq!((m.len(), m.size(), m.is_empty()), (4, 4, false));
    assert_eq!(m["missing"], JsonNull);
    assert_eq!(m.to_string(), r#"{"b":"two","c":30,"d":"four","e":{"f":null}}"#);
    // The object it came from is as it was.
    assert_eq!(object.to_string(), r#"{"a":1,"b":2,"c":3}"#);
    let changed = m.into_json_object();
    assert_eq!(changed.to_string(), r#"{"b":"two","c":30,"d":"four","e":{"f":null}}"#);
    // A key removed and the others still found where they are.
    let mut m = changed.into_mutable_map();
    m.remove("c");
    assert_eq!(m.get("d"), Some(&json_of!("four")));
    assert_eq!(m.get("e"), Some(&json_of!({ "f": null })));
    m["c"] = json_of!(true);
    assert_eq!(JsonObject::from(m.clone()).to_string(), r#"{"b":"two","d":"four","e":{"f":null},"c":true}"#);
    assert_eq!(JsonElement::from(m.clone()).to_string(), r#"{"b":"two","d":"four","e":{"f":null},"c":true}"#);
    m.clear();
    assert!(m.is_empty());
    assert_eq!(m.into_json_object().to_string(), "{}");
}

#[test]
fn a_mutable_map_is_built_and_compared_as_a_map() {
    let mut m: MutableJsonObject = [("a", 1), ("b", 2)].into_iter().collect();
    m.extend([("c", 3)]);
    m.put_all([("a", json_of!(10))]);
    let mut n = MutableJsonObject::new();
    n["c"] = json_of!(3);
    n["b"] = json_of!(2);
    n["a"] = json_of!(10);
    assert_eq!(m, n);
    assert_eq!(m.iter().map(|(k, _)| k).collect::<Vec<_>>(), ["a", "b", "c"]);
    assert_eq!(format!("{m:?}"), r#"{"a":10,"b":2,"c":3}"#);
    assert_eq!(MutableJsonObject::from(json_of!({ "x": 1 }).json_object()).get("x"), Some(&json_of!(1)));
}

#[test]
fn plus_and_minus_are_changed_copies() {
    let object = json_of!({ "a": 1, "b": 2 }).json_object();
    let plus = object.plus("c", 3).plus("a", "one");
    assert_eq!(plus.to_string(), r#"{"a":"one","b":2,"c":3}"#);
    assert_eq!(plus.minus("b").to_string(), r#"{"a":"one","c":3}"#);
    assert_eq!(plus.minus("missing"), plus);
    assert_eq!(object.to_string(), r#"{"a":1,"b":2}"#);

    let array = JsonArray::new([1, 2]);
    assert_eq!(array.plus("x").to_string(), r#"[1,2,"x"]"#);
    let mut list = array.to_mutable_list();
    list.push(json_of!(3));
    list.remove(0);
    assert_eq!(JsonArray::from(list).to_string(), "[2,3]");
    assert_eq!(array.to_string(), "[1,2]");
    assert_eq!(array.clone().into_mutable_list().len(), 2);
}

// ---- Panic-free reads ----

#[test]
fn an_index_chain_reads_null_where_there_is_nothing() {
    let e = parse(r#"{"a":{"b":[10,{"c":"deep"}]},"s":"text","n":5,"z":null}"#);
    assert_eq!(e["a"]["b"][1]["c"].as_str(), Some("deep"));
    assert_eq!(e["a"]["b"][0].as_u64(), Some(10));
    // A missing key, an index out of range, a step into a string, a number, null, an array by key, an object by
    // index: JsonNull, never a panic.
    assert_eq!(e["missing"], JsonNull);
    assert_eq!(e["missing"]["deeper"][3], JsonNull);
    assert_eq!(e["a"]["b"][2], JsonNull);
    assert_eq!(e["a"]["b"][usize::MAX], JsonNull);
    assert_eq!(e["s"]["x"], JsonNull);
    assert_eq!(e["s"][0], JsonNull);
    assert_eq!(e["n"]["x"], JsonNull);
    assert_eq!(e["z"]["x"], JsonNull);
    assert_eq!(e["a"]["b"]["c"], JsonNull);
    assert_eq!(e["a"][0], JsonNull);
    assert!(e["missing"].is_null());
    assert_eq!(e["missing"].as_str(), None);
    // By a String's reference too.
    let key = String::from("s");
    assert_eq!(e[&key].as_str(), Some("text"));
    let object = e.json_object();
    assert_eq!(object["n"].as_i64(), Some(5));
    assert_eq!(object[&key].as_str(), Some("text"));
    assert_eq!(object["missing"], JsonNull);
    let array = e["a"]["b"].json_array();
    assert_eq!(array[0].int_or_null(), Some(10));
    assert_eq!(array[5], JsonNull);
    // A range is still the slice's.
    assert_eq!(array[1..].len(), 1);
    assert_eq!(array[..1], [json_of!(10)]);
    assert_eq!(array[..].len(), 2);
    assert_eq!(array[0..=1].len(), 2);
}

#[test]
fn the_json_types_readers_are_serde_jsons() {
    let e = parse(
        r#"{"s":"12","i":-3,"u":18446744073709551615,"f":1.5,"x":1e3,"t":true,"st":"true","z":null,"o":{},"a":[]}"#,
    );
    assert_eq!(e["s"].as_str(), Some("12"));
    assert_eq!(e["i"].as_str(), None);
    assert_eq!(e["t"].as_str(), None);
    assert_eq!(e["z"].as_str(), None);
    assert_eq!(e["o"].as_str(), None);
    assert_eq!(e["i"].as_i64(), Some(-3));
    assert_eq!(e["i"].as_u64(), None);
    assert_eq!(e["u"].as_u64(), Some(u64::MAX));
    assert_eq!(e["u"].as_i64(), None);
    assert_eq!(e["x"].as_u64(), Some(1000));
    assert_eq!(e["f"].as_i64(), None);
    assert_eq!(e["s"].as_i64(), None);
    assert_eq!(e["s"].as_u64(), None);
    assert_eq!(e["f"].as_f64(), Some(1.5));
    assert_eq!(e["i"].as_f64(), Some(-3.0));
    assert_eq!(e["s"].as_f64(), None);
    assert_eq!(e["t"].as_f64(), None);
    assert_eq!(e["t"].as_bool(), Some(true));
    assert_eq!(e["st"].as_bool(), None);
    assert_eq!(e["i"].as_bool(), None);
    assert!(e["o"].is_object() && e["a"].is_array() && e["s"].is_string() && e["t"].is_boolean());
    assert!(e["i"].is_number() && e["f"].is_number() && !e["s"].is_number() && !e["t"].is_number());
    assert!(!e["z"].is_number() && !e["z"].is_string() && !e["z"].is_boolean() && !e["o"].is_array());
    assert_eq!(e["a"].as_array().map(|a| a.len()), Some(0));
    assert_eq!(e["o"].as_object().map(|o| o.len()), Some(0));
}

#[test]
fn kotlinxs_or_null_readers_are_on_the_element() {
    let e = parse(r#"{"s":"12","i":-3,"big":9999999999,"f":1.5,"t":true,"st":"false","z":null,"o":{"k":1}}"#);
    assert_eq!(e["s"].content_or_null(), Some("12".into()));
    assert_eq!(e["i"].content_or_null(), Some("-3".into()));
    assert_eq!(e["z"].content_or_null(), None);
    assert_eq!(e["o"].content_or_null(), None);
    assert_eq!(e["missing"].content_or_null(), None);
    // kotlinx reads a string's content as a number or a boolean too.
    assert_eq!(e["s"].int_or_null(), Some(12));
    assert_eq!(e["big"].int_or_null(), None);
    assert_eq!(e["big"].long_or_null(), Some(9_999_999_999));
    assert_eq!(e["f"].double_or_null(), Some(1.5));
    assert_eq!(e["f"].float_or_null(), Some(1.5));
    assert_eq!(e["f"].long_or_null(), None);
    assert_eq!(e["st"].boolean_or_null(), Some(false));
    assert_eq!(e["t"].boolean_or_null(), Some(true));
    assert_eq!(e["z"].boolean_or_null(), None);
    assert_eq!(e["o"].int_or_null(), None);
    assert_eq!(e["o"].double_or_null(), None);
    assert_eq!(e["missing"].long_or_null(), None);
}

#[test]
fn a_serde_json_apps_calls_read_the_same() {
    // What an app moving from serde_json's `Value` writes (Konrul's API lines): each call in its kompoz-json form.
    let reason = "busy";
    let error: Option<String> = Some("timeout".into());
    let mut body = MutableJsonObject::new();
    body["reason"] = reason.into();
    if let Some(e) = &error {
        body["error"] = json_of!(e);
    }
    assert_eq!(body.to_string(), r#"{"reason":"busy","error":"timeout"}"#);

    let parsed = Json.try_parse_to_json_element("not json").unwrap_or_default();
    assert!(parsed.is_null() && parsed["id"].as_u64().is_none());

    let request = Json
        .try_parse_to_json_element(r#"{"id":4,"method":"files.tree","params":{"path":"/a","tag":2}}"#)
        .unwrap_or_default();
    assert_eq!(request["id"].as_u64().unwrap_or(0), 4);
    assert_eq!(request["method"].as_str().unwrap_or_default(), "files.tree");
    assert_eq!(request["params"]["path"].as_str(), Some("/a"));
    assert_eq!(request["params"]["missing"].as_str().unwrap_or("?"), "?");

    let JsonElement::Object(object) = request else { panic!("an object") };
    let mut line = object.into_mutable_map();
    line["event"] = "received".into();
    line.remove("params");
    assert_eq!(JsonElement::from(line).to_string(), r#"{"id":4,"method":"files.tree","event":"received"}"#);
}
