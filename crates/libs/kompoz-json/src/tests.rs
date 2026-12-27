use crate::*;
use kompoz_runtime::kt::{KtIterable, KtList};

fn parse(text: &str) -> JsonElement {
    Json.parse_to_json_element(text)
}

fn error(text: &str) -> JsonDecodingException {
    Json.try_parse_to_json_element(text).expect_err(text)
}

fn panic_text(f: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let payload = std::panic::catch_unwind(f).expect_err("a panic");
    payload.downcast_ref::<String>().cloned().unwrap_or_default()
}

#[test]
fn a_text_is_read_and_written_back_as_it_was() {
    for text in [
        r#"{"a":1,"b":[true,false,null],"c":{"d":"e"},"f":-0.5e-3,"g":"ş😀"}"#,
        r#"[]"#,
        r#"{}"#,
        r#""x""#,
        r#"12345678901234567890123"#,
        r#"[{"z":0,"a":1E+2}]"#,
    ] {
        assert_eq!(parse(text).to_string(), text);
    }
    // (whitespace around and inside is dropped)
    assert_eq!(parse(" {\n\t\"a\" : [ 1 , 2 ] }\r\n").to_string(), r#"{"a":[1,2]}"#);
}

#[test]
fn the_readers_are_kotlinxs() {
    let e = parse(
        r#"{"ok":true,"n":42,"big":9007199254740993,"pi":3.25,"s":"12","none":null,"list":[1,"x"],"e":1e2,"neg":-7}"#,
    );
    let o = e.json_object();
    assert_eq!(o.size(), 9);
    assert!(o.get("ok").unwrap().json_primitive().boolean());
    assert_eq!(o.get("n").unwrap().json_primitive().int(), 42);
    assert_eq!(o.get("big").unwrap().json_primitive().long(), 9007199254740993);
    assert_eq!(o.get("big").unwrap().json_primitive().int_or_null(), None);
    assert_eq!(o.get("pi").unwrap().json_primitive().double(), 3.25);
    assert_eq!(o.get("pi").unwrap().json_primitive().long_or_null(), None);
    assert_eq!(o.get("pi").unwrap().json_primitive().float(), 3.25);
    // (a string's content reads as a number too, as kotlinx's does)
    let s = o.get("s").unwrap().json_primitive();
    assert!(s.is_string());
    assert_eq!((s.content(), s.int()), ("12".to_string(), 12));
    let none = o.get("none").unwrap();
    assert!(none.is_null() && none == JsonNull);
    assert_eq!(none.json_primitive().content(), "null");
    assert_eq!(none.json_primitive().content_or_null(), None);
    assert_eq!(none.json_primitive().int_or_null(), None);
    assert_eq!(o.get("list").unwrap().json_array().get(1).json_primitive().content(), "x");
    assert_eq!(o.get("e").unwrap().json_primitive().int(), 100);
    assert_eq!(o.get("neg").unwrap().json_primitive().long(), -7);
    assert_eq!(o.get("missing"), None);
    assert_eq!(e.get("n").map(|n| n.json_primitive().int()), Some(42));
    assert!(!o.get("n").unwrap().json_primitive().is_string());
    assert_eq!(JsonPrimitive::new("true").boolean_or_null(), Some(true));
    assert_eq!(JsonPrimitive::new("True").boolean_or_null(), None);
}

#[test]
fn a_reader_of_another_kind_throws_as_kotlinxs_does() {
    let e = parse(r#"{"a":[1]}"#);
    let text = panic_text(|| {
        parse("1").json_object();
    });
    assert_eq!(
        text,
        "IllegalArgumentException: Element class kotlinx.serialization.json.JsonLiteral is not a JsonObject"
    );
    let text = panic_text(move || {
        e.json_object().get("a").unwrap().json_primitive();
    });
    assert!(text.contains("JsonArray is not a JsonPrimitive"), "{text}");
    let text = panic_text(|| {
        JsonPrimitive::new("x").int();
    });
    assert_eq!(text, "NumberFormatException: x is not an Int");
    let text = panic_text(|| {
        JsonPrimitive::new(1).boolean();
    });
    assert_eq!(text, "IllegalStateException: 1 does not represent a Boolean");
    let thrown = kompoz_runtime::kt::Throwable::of_text(&panic_text(|| {
        Json.parse_to_json_element("{");
    }));
    assert!(thrown.is_a("SerializationException") && thrown.is_a("IllegalArgumentException"));
}

#[test]
fn objects_keep_their_order_and_a_key_read_twice_keeps_its_first_place() {
    let o = parse(r#"{"z":1,"a":2,"z":3}"#).json_object();
    assert_eq!(o.keys(), ["z", "a"]);
    assert_eq!(o.get("z").unwrap().json_primitive().int(), 3);
    assert_eq!(o.to_string(), r#"{"z":3,"a":2}"#);
    // (equal as maps: whatever their order)
    assert_eq!(parse(r#"{"a":1,"b":2}"#), parse(r#"{"b":2,"a":1}"#));
    assert_ne!(parse(r#"{"a":1}"#), parse(r#"{"a":"1"}"#));
    assert_ne!(parse("[1,2]"), parse("[2,1]"));
}

#[test]
fn strings_are_escaped_as_kotlinx_escapes_them() {
    let s = "q\" b\\ s/ \u{8}\u{c}\n\r\t \u{1} \u{1f} \u{7f} \u{2028} ş 😀";
    assert_eq!(quote(s), "\"q\\\" b\\\\ s/ \\b\\f\\n\\r\\t \\u0001 \\u001f \u{7f} \u{2028} ş 😀\"");
    let read = parse(r#""\"\\\/\b\f\n\r\t\u0041\u00e7\ud83d\ude00""#);
    assert_eq!(read.json_primitive().content(), "\"\\/\u{8}\u{c}\n\r\tAç😀");
    // (written back with kotlinx's escapes: `\/` and `\u0041` aren't kept as they were written)
    assert_eq!(read.to_string(), "\"\\\"\\\\/\\b\\f\\n\\r\\tAç😀\"");
    assert_eq!(parse(&quote(s)).json_primitive().content(), s);
}

#[test]
fn numbers_keep_their_text_and_kotlins_are_written_as_kotlin_writes_them() {
    assert_eq!(parse("-0").to_string(), "-0");
    assert_eq!(parse("1.50").to_string(), "1.50");
    assert_eq!(parse("1e400").json_primitive().double(), f64::INFINITY);
    assert_eq!(JsonPrimitive::new(1.0).to_string(), "1.0");
    assert_eq!(JsonPrimitive::new(1e10).to_string(), "1.0E10");
    assert_eq!(JsonPrimitive::new(0.1_f32).to_string(), "0.1");
    assert_eq!(JsonPrimitive::new(-3_i64).to_string(), "-3");
    assert_eq!(JsonPrimitive::new(u64::MAX).long_or_null(), None);
    assert_eq!(JsonPrimitive::new(true).to_string(), "true");
    assert_eq!(JsonPrimitive::new("1").to_string(), "\"1\"");
    assert_eq!(JsonPrimitive::new(None::<i32>), JsonPrimitive::NULL);
    assert_eq!(JsonPrimitive::new(Some("a")).content(), "a");
}

#[test]
fn builders_build_what_kotlinxs_do() {
    let o = build_json_object(|b| {
        b.put("id", 7);
        b.put("method", "devices.list");
        b.put("ratio", 0.5);
        b.put("none", JsonNull);
        b.put("maybe", None::<String>);
        b.put_json_object("params", |p| {
            p.put("online", true);
        });
        b.put_json_array("fields", |a| {
            a.add("name");
            a.add(2);
            a.add_json_object(|o| {
                o.put("k", "v");
            });
            a.add_json_array(|_| {});
            a.add_all(["x", "y"]);
        });
        assert_eq!(b.put("id", 8), Some(JsonElement::from(7)));
    });
    assert_eq!(
        o.to_string(),
        r#"{"id":8,"method":"devices.list","ratio":0.5,"none":null,"maybe":null,"params":{"online":true},"fields":["name",2,{"k":"v"},[],"x","y"]}"#
    );
    let a = build_json_array(|a| {
        a.add(JsonObject::new([("a", 1)]));
        a.add(JsonArray::new(["b"]));
    });
    assert_eq!(a.to_string(), r#"[{"a":1},["b"]]"#);
    assert_eq!(a.size(), 2);
    assert_eq!(a.kt_iter().count(), 2);
}

#[test]
fn pretty_printing_is_kotlinxs() {
    let pretty = Json::new(|b| b.pretty_print = true);
    let e = parse(r#"{"a":1,"b":[true,{}],"c":[],"d":{"e":"f"}}"#);
    assert_eq!(
        pretty.encode_to_string_with(JsonElement::serializer(), &e),
        "{\n    \"a\": 1,\n    \"b\": [\n        true,\n        {}\n    ],\n    \"c\": [],\n    \"d\": {\n        \"e\": \"f\"\n    }\n}"
    );
    let tabs = Json::with_base(&pretty, |b| b.set_pretty_print_indent("\t".into()));
    assert_eq!(tabs.encode_element_to_string(&parse("[1]")), "[\n\t1\n]");
    assert_eq!(Json.encode_to_string_with(JsonElement::serializer(), &e), e.to_string());
    let text = panic_text(|| {
        Json::new(|b| b.pretty_print_indent = "x".into());
    });
    assert!(text.starts_with("IllegalArgumentException: Only whitespace"), "{text}");
}

#[test]
fn a_number_json_cant_hold_is_refused_where_it_is_encoded() {
    let e = JsonElement::from(build_json_object(|b| {
        b.put("x", f64::NAN);
    }));
    assert_eq!(e.to_string(), r#"{"x":NaN}"#);
    let error = Json.try_encode_to_string_with(JsonElement::serializer(), &e).expect_err("NaN");
    assert!(error.to_string().starts_with("SerializationException: Unexpected special floating-point value NaN"));
    let allowed = Json::new(|b| b.allow_special_floating_point_values = true);
    assert_eq!(allowed.encode_element_to_string(&e), r#"{"x":NaN}"#);
}

#[test]
fn decoding_through_a_serializer_checks_the_kind() {
    let o = Json.decode_from_string_with(JsonObject::serializer(), r#" {"a":1}"#);
    assert_eq!(o.len(), 1);
    let error = Json.try_decode_from_string_with(JsonArray::serializer(), r#" {"a":1}"#).expect_err("not an array");
    assert_eq!(error.offset, 1);
    assert_eq!(error.reason, "Expected JsonArray, but had JsonObject instead");
    let p = Json.decode_from_string_with(JsonPrimitive::serializer(), "\"s\"");
    assert_eq!(p.content(), "s");
}

#[test]
fn malformed_texts_are_errors_with_their_place() {
    for (text, offset, reason) in [
        ("", 0, "Expected a value, but had EOF instead"),
        ("   ", 3, "Expected a value, but had EOF instead"),
        ("{,}", 1, "Expected quotation mark '\"', but had ',' instead"),
        ("{\"a\":1,}", 7, "Trailing comma before the end of JSON object"),
        ("[1,]", 3, "Trailing comma before the end of JSON array"),
        ("[1 2]", 3, "Expected ',' or ']', but had '2' instead"),
        ("{\"a\" 1}", 5, "Expected colon ':', but had '1' instead"),
        ("{a:1}", 1, "Expected quotation mark '\"', but had 'a' instead"),
        ("[01]", 1, "Leading zeros aren't allowed in a number"),
        ("[-]", 2, "Expected a digit, but had ']' instead"),
        ("[1.]", 3, "Expected a digit after the decimal point, but had ']' instead"),
        ("[1e]", 3, "Expected a digit in the exponent, but had ']' instead"),
        ("[.5]", 1, "Expected a value, but had '.' instead"),
        ("[+1]", 1, "Expected a value, but had '+' instead"),
        ("[1x]", 2, "Unexpected symbol 'x' in numeric literal"),
        ("[NaN]", 1, "Expected a value, but had 'N' instead"),
        ("[tru]", 1, "Unexpected literal: expected 'true' (a string must be quoted)"),
        ("[nulls]", 1, "Unexpected literal: expected 'null' (a string must be quoted)"),
        ("\"abc", 0, "Unterminated string: EOF before its closing quotation mark"),
        ("\"a\tb\"", 2, "Unescaped control character '\\t' in a string"),
        ("\"\\x\"", 2, "Invalid escaped char 'x'"),
        ("\"\\u12g4\"", 3, "Invalid \\u escape: four hexadecimal digits expected"),
        ("\"\\ud800\"", 1, "Lone high surrogate in a \\u escape"),
        ("\"\\udc00\"", 1, "Lone low surrogate in a \\u escape"),
        ("\"\\ud800\\u0041\"", 1, "A high surrogate not followed by a low one"),
        ("[1] [2]", 4, "Expected EOF after parsing, but had '[' instead"),
        ("// c\n1", 0, "Expected a value, but had '/' instead"),
        ("'a'", 0, "Expected a value, but had ''' instead"),
    ] {
        let e = error(text);
        assert_eq!((e.offset, e.reason.as_str()), (offset, reason), "{text:?}");
    }
}

#[test]
fn an_error_says_its_line_column_and_path() {
    let e = error("{\n  \"files\": [\n    {\"name\": \"ş\", \"size\": x}\n  ]\n}");
    assert_eq!((e.line, e.column, e.offset), (3, 27, 42));
    assert_eq!(e.path, "$.files[0].size");
    assert_eq!(e.input, "{\n  \"files\": [\n    {\"name\": \"ş\", \"size\": x}\n  ]\n}");
    assert!(
        e.to_string().starts_with(
            "SerializationException: Unexpected JSON token at offset 42: Expected a value, but had 'x' instead at path: $.files[0].size (line 3, column 27)\nJSON input: {"
        ),
        "{e}"
    );
    // (a long text's input is the text around the place)
    let long = format!("[{}x]", "1,".repeat(200));
    let e = error(&long);
    assert!(e.input.starts_with(".....") && e.input.ends_with("x]") && e.input.len() < 140, "{}", e.input);
    assert_eq!(e.path, "$[200]");
}

#[test]
fn nesting_deeper_than_the_limit_is_an_error_not_an_overflow() {
    let ok = format!("{}{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
    assert_eq!(parse(&ok).to_string(), ok);
    let deep = format!("{}{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
    let e = error(&deep);
    assert_eq!(e.offset, MAX_DEPTH);
    assert_eq!(e.reason, format!("Objects and arrays nest deeper than {MAX_DEPTH} levels"));
    let objects = format!("{}1{}", "{\"a\":".repeat(MAX_DEPTH + 1), "}".repeat(MAX_DEPTH + 1));
    assert!(Json.try_parse_to_json_element(&objects).is_err());
    // (far deeper: still an error, at once)
    assert!(Json.try_parse_to_json_element(&"[".repeat(1_000_000)).is_err());
}

#[test]
fn every_value_survives_a_round_trip_through_both_writers() {
    let text = r#"{"a":[1,-2.5e3,"x\n",true,false,null,{"b":{}},[]],"c":"\u0000"}"#;
    let e = parse(text);
    let pretty = Json::new(|b| b.pretty_print = true).encode_element_to_string(&e);
    assert_eq!(parse(&pretty), e);
    assert_eq!(parse(&e.to_string()), e);
}

#[test]
fn elements_cross_threads() {
    fn shared<T: Send + Sync>(_: &T) {}
    let e = parse(r#"{"a":[1]}"#);
    shared(&e);
    let back = std::thread::spawn(move || e.json_object().get("a").unwrap().json_array().len()).join();
    assert_eq!(back.ok(), Some(1));
}

#[test]
fn kotlin_writes_elements_as_their_json() {
    use kompoz_runtime::kt::KtToString;
    assert_eq!(parse(r#"{"a":[1,"b"]}"#).kt_to_string(), r#"{"a":[1,"b"]}"#);
    assert_eq!(JsonNull.kt_to_string(), "null");
}

#[cfg(feature = "serde")]
#[test]
fn an_element_is_a_serde_value() {
    let e = parse(r#"{"a":[1,-2,2.5,18446744073709551615,"x",true,null],"b":{}}"#);
    let text = serde_json::to_string(&e).expect("written by serde_json");
    assert_eq!(text, r#"{"a":[1,-2,2.5,18446744073709551615,"x",true,null],"b":{}}"#);
    let back: JsonElement = serde_json::from_str(&text).expect("read by serde_json");
    assert_eq!(back, e);
    let o: JsonObject = serde_json::from_str(r#"{"k":1.0}"#).expect("an object");
    assert_eq!(o.to_string(), r#"{"k":1.0}"#);
}
