//! kotlinx.serialization's typed JSON as kompoz-json has it: `#[derive(Serializable)]` types written and read back
//! by a configured `Json`, each attribute and configuration property doing what kotlinx's do, and each error saying
//! where.

use kompoz_json::{
    Json, JsonArray, JsonDecoder, JsonElement, JsonEncoder, JsonNull, JsonObject, JsonPrimitive, Serializable,
    SerializationException, build_json_object,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::rc::Rc;

#[derive(Serializable, Debug, Clone, PartialEq)]
struct Project {
    name: String,
    #[serial_name("lang")]
    #[default_value("Kotlin".to_string())]
    language: String,
}

#[test]
fn a_class_is_its_properties_in_order_and_a_default_is_left_out_unless_asked_for() {
    let p = Project { name: "kotlinx.serialization".into(), language: "Kotlin".into() };
    assert_eq!(Json.encode_to_string(&p), r#"{"name":"kotlinx.serialization"}"#);
    let all = Json::new(|j| j.encode_defaults = true);
    assert_eq!(all.encode_to_string(&p), r#"{"name":"kotlinx.serialization","lang":"Kotlin"}"#);
    let rust = Project { name: "kompoz".into(), language: "Rust".into() };
    assert_eq!(Json.encode_to_string(&rust), r#"{"name":"kompoz","lang":"Rust"}"#);
    assert_eq!(Json.decode_from_string::<Project>(r#"{"name":"kotlinx.serialization"}"#), p);
    assert_eq!(Json.decode_from_string::<Project>(r#"{"lang":"Rust","name":"kompoz"}"#), rust);
}

#[test]
fn an_element_written_with_json_of_reads_as_a_type_and_a_type_reads_as_an_element() {
    let name = "kompoz";
    let element = kompoz_json::json_of!({ "name": name, "lang": "Rust" });
    let rust = Project { name: name.into(), language: "Rust".into() };
    assert_eq!(Json.decode_from_json_element::<Project>(&element), rust);
    let back = Json.encode_to_json_element(&rust);
    assert_eq!(back, element);
    assert_eq!(back["lang"].as_str(), Some("Rust"));
}

#[test]
fn a_missing_property_is_an_error_at_its_object() {
    let e = Json.try_decode_from_string::<Project>(r#"{"lang":"Rust"}"#).expect_err("no name");
    assert_eq!(e.reason, "Field 'name' is required for type with serial name 'Project', but it was missing");
    assert_eq!((e.offset, e.path.as_str()), (0, "$"));
    #[derive(Serializable, Debug, PartialEq)]
    struct Outer {
        inner: Vec<Project>,
    }
    let text = r#"{"inner":[{"name":"a"},{"lang":"x"}]}"#;
    let e = Json.try_decode_from_string::<Outer>(text).expect_err("no name");
    assert_eq!(e.path, "$.inner[1]");
    assert_eq!(e.offset, text.find(r#"{"lang"#).unwrap());
    assert!(
        e.to_string().starts_with("SerializationException: Unexpected JSON token at offset 23: Field 'name'"),
        "{e}"
    );
}

#[test]
fn an_unknown_key_is_an_error_at_its_value_unless_ignored() {
    let text = r#"{"name":"a","extra":{"deep":[1]}}"#;
    let e = Json.try_decode_from_string::<Project>(text).expect_err("unknown key");
    assert!(e.reason.starts_with("Encountered an unknown key 'extra'"), "{}", e.reason);
    assert_eq!(e.path, "$.extra");
    assert_eq!(e.offset, text.find("{\"deep").unwrap());
    let lenient = Json::new(|j| j.ignore_unknown_keys = true);
    assert_eq!(lenient.decode_from_string::<Project>(text).name, "a");

    #[derive(Serializable, Debug, PartialEq)]
    #[json_ignore_unknown_keys]
    struct Loose {
        a: i32,
    }
    assert_eq!(Json.decode_from_string::<Loose>(r#"{"b":1,"a":2}"#), Loose { a: 2 });
}

#[test]
fn a_value_of_another_kind_is_an_error_at_its_place() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Sizes {
        sizes: Vec<u32>,
    }
    let text = r#"{"sizes":[1,2,"3"]}"#;
    let e = Json.try_decode_from_string::<Sizes>(text).expect_err("a string");
    assert_eq!(e.path, "$.sizes[2]");
    assert_eq!(e.offset, 14);
    assert_eq!(e.reason, "Expected a number (a UInt), but had JsonPrimitive \"3\" instead");
    let e = Json.try_decode_from_string::<Sizes>(r#"{"sizes":[-1]}"#).expect_err("negative");
    assert_eq!(e.reason, "Failed to parse literal '-1' as a UInt value");
    let e = Json.try_decode_from_string::<Sizes>(r#"{"sizes":{}}"#).expect_err("an object");
    assert_eq!(e.reason, "Expected JsonArray, but had JsonObject {} as the serialized body of a list");
    let e = Json.try_decode_from_string::<Project>(r#"[1]"#).expect_err("an array");
    assert_eq!(e.reason, "Expected JsonObject, but had JsonArray [1] as the serialized body of Project");
    let e = Json.try_decode_from_string::<Project>(r#"{"name":5}"#).expect_err("a number");
    assert_eq!(e.reason, "Expected a string, but had JsonPrimitive 5 instead");
    // (what isn't JSON is the parser's error)
    let e = Json.try_decode_from_string::<Project>(r#"{"name":}"#).expect_err("not JSON");
    assert_eq!(e.reason, "Expected a value, but had '}' instead");
}

#[test]
fn numbers_are_read_as_kotlinx_reads_them_and_written_as_rust_holds_them() {
    #[derive(Serializable, Debug, PartialEq)]
    struct N {
        a: i8,
        b: i64,
        c: u64,
        d: f64,
        e: f32,
        f: usize,
    }
    let n = N { a: -128, b: i64::MIN, c: u64::MAX, d: 0.1, e: 0.1, f: 7 };
    let text = Json.encode_to_string(&n);
    assert_eq!(text, r#"{"a":-128,"b":-9223372036854775808,"c":18446744073709551615,"d":0.1,"e":0.1,"f":7}"#);
    assert_eq!(Json.decode_from_string::<N>(&text), n);
    // (an exponent that keeps it an integer is one, as kotlinx's `long` reads it; a fraction isn't)
    let n = Json.decode_from_string::<N>(r#"{"a":1e2,"b":2500e-2,"c":0,"d":1,"e":-2.5E3,"f":3}"#);
    assert_eq!((n.a, n.b, n.d, n.e), (100, 25, 1.0, -2500.0));
    let e = Json.try_decode_from_string::<N>(r#"{"a":128,"b":0,"c":0,"d":0,"e":0,"f":0}"#).expect_err("too big");
    assert_eq!(e.reason, "Failed to parse literal '128' as a byte value");
    let e = Json.try_decode_from_string::<N>(r#"{"a":1.5,"b":0,"c":0,"d":0,"e":0,"f":0}"#).expect_err("a fraction");
    assert_eq!(e.path, "$.a");
}

#[test]
fn a_number_json_cant_hold_is_refused_unless_allowed() {
    let e = Json.try_encode_to_string(&f64::NAN).expect_err("NaN");
    assert!(e.to_string().starts_with("SerializationException: Unexpected special floating-point value NaN"), "{e}");
    let allowed = Json::new(|j| j.allow_special_floating_point_values = true);
    assert_eq!(allowed.encode_to_string(&vec![f64::INFINITY, f64::NEG_INFINITY]), "[Infinity,-Infinity]");
    let element = build_json_object(|o| {
        o.put("x", f64::NAN);
    });
    assert!(Json.try_encode_to_string(&JsonElement::from(element.clone())).is_err());
    assert_eq!(allowed.encode_to_string(&element), r#"{"x":NaN}"#);
}

#[derive(Serializable, Debug, Clone, PartialEq)]
struct Nullable {
    a: Option<String>,
    #[default_value]
    b: Option<i32>,
}

#[test]
fn nulls_are_written_unless_explicit_nulls_is_off_and_then_a_missing_nullable_reads_as_null() {
    let v = Nullable { a: None, b: None };
    assert_eq!(Json.encode_to_string(&v), r#"{"a":null}"#);
    assert_eq!(Json::new(|j| j.encode_defaults = true).encode_to_string(&v), r#"{"a":null,"b":null}"#);
    let implicit = Json::new(|j| {
        j.explicit_nulls = false;
        j.encode_defaults = true;
    });
    assert_eq!(implicit.encode_to_string(&v), "{}");
    assert_eq!(implicit.decode_from_string::<Nullable>("{}"), v);
    let e = Json.try_decode_from_string::<Nullable>("{}").expect_err("a is required");
    assert_eq!(e.reason, "Field 'a' is required for type with serial name 'Nullable', but it was missing");
    assert_eq!(Json.decode_from_string::<Nullable>(r#"{"a":"x","b":3}"#), Nullable { a: Some("x".into()), b: Some(3) });
}

#[derive(Serializable, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[serial_names("lowercase")]
enum Color {
    #[default]
    Red,
    #[json_names("verde")]
    Green,
    #[serial_name("BLUE!")]
    Blue,
}

#[test]
fn an_enum_class_is_its_entrys_serial_name() {
    assert_eq!(Json.encode_to_string(&vec![Color::Red, Color::Green, Color::Blue]), r#"["red","green","BLUE!"]"#);
    assert_eq!(
        Json.decode_from_string::<Vec<Color>>(r#"["BLUE!","verde","red"]"#),
        [Color::Blue, Color::Green, Color::Red]
    );
    let e = Json.try_decode_from_string::<Vec<Color>>(r#"["red","pink"]"#).expect_err("pink");
    assert_eq!(e.reason, "Color does not contain element with name 'pink'");
    assert_eq!(e.path, "$[1]");
    let e = Json.try_decode_from_string::<Color>("1").expect_err("a number");
    assert_eq!(e.reason, "Expected a string, but had JsonPrimitive 1 instead");
    let any_case = Json::new(|j| j.decode_enums_case_insensitive = true);
    assert_eq!(any_case.decode_from_string::<Color>(r#""GREEN""#), Color::Green);
    assert_eq!(any_case.decode_from_string::<Color>(r#""blue!""#), Color::Blue);
    let no_alternatives = Json::new(|j| j.use_alternative_names = false);
    assert!(no_alternatives.try_decode_from_string::<Color>(r#""verde""#).is_err());
}

#[test]
fn coerce_input_values_reads_a_null_or_an_unknown_entry_as_the_default() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Paint {
        #[default_value]
        color: Color,
        #[default_value(3)]
        coats: u32,
        maybe: Option<Color>,
    }
    let text = r#"{"color":"pink","coats":null,"maybe":null}"#;
    assert!(Json.try_decode_from_string::<Paint>(text).is_err());
    let coercing = Json::new(|j| j.coerce_input_values = true);
    assert_eq!(coercing.decode_from_string::<Paint>(text), Paint { color: Color::Red, coats: 3, maybe: None });
    // (a nullable property without a default isn't coerced: its unknown entry stays an error)
    let e = coercing.try_decode_from_string::<Paint>(r#"{"maybe":"pink"}"#).expect_err("pink");
    assert_eq!(e.path, "$.maybe");
}

#[derive(Serializable, Debug, Clone, PartialEq)]
#[serial_names("snake_case")]
enum Shape {
    Circle {
        radius: f64,
    },
    RoundedRect {
        w: f64,
        h: f64,
        #[default_value(4.0)]
        corner: f64,
    },
    Empty,
    Labeled(Project),
}

#[test]
fn a_sealed_class_is_its_subclasss_properties_after_the_discriminator() {
    let shapes = vec![
        Shape::Circle { radius: 1.5 },
        Shape::RoundedRect { w: 2.0, h: 3.0, corner: 4.0 },
        Shape::Empty,
        Shape::Labeled(Project { name: "p".into(), language: "Go".into() }),
    ];
    let text = Json.encode_to_string(&shapes);
    assert_eq!(
        text,
        r#"[{"type":"circle","radius":1.5},{"type":"rounded_rect","w":2.0,"h":3.0},{"type":"empty"},{"type":"labeled","name":"p","lang":"Go"}]"#
    );
    assert_eq!(Json.decode_from_string::<Vec<Shape>>(&text), shapes);
    // (the discriminator may come anywhere in the object)
    assert_eq!(Json.decode_from_string::<Shape>(r#"{"radius":2,"type":"circle"}"#), Shape::Circle { radius: 2.0 });
    let other = Json::new(|j| j.class_discriminator = "kind".into());
    assert_eq!(other.encode_to_string(&Shape::Empty), r#"{"kind":"empty"}"#);
    assert_eq!(other.decode_from_string::<Shape>(r#"{"kind":"empty"}"#), Shape::Empty);
}

#[test]
fn an_unknown_or_missing_subclass_is_an_error_unless_a_variant_is_the_default_deserializer() {
    let e = Json.try_decode_from_string::<Shape>(r#"{"type":"square","side":1}"#).expect_err("square");
    assert!(
        e.reason.starts_with("Serializer for subclass 'square' is not found in the polymorphic scope of 'Shape'"),
        "{}",
        e.reason
    );
    assert_eq!((e.path.as_str(), e.offset), ("$.type", 8));
    let e = Json.try_decode_from_string::<Shape>(r#"{"radius":1}"#).expect_err("no type");
    assert_eq!(
        e.reason,
        "Class discriminator 'type' was missing and no default serializers were registered in the polymorphic scope of 'Shape'."
    );
    let e = Json.try_decode_from_string::<Shape>(r#"{"type":"empty","x":1}"#).expect_err("x unknown");
    assert_eq!(e.path, "$.x");
    let e = Json.try_decode_from_string::<Shape>(r#"{"type":"labeled","name":"a","x":1}"#).expect_err("x unknown");
    assert_eq!(e.path, "$.x");

    #[derive(Serializable, Debug, PartialEq)]
    #[serial_names("snake_case")]
    #[json_class_discriminator("event")]
    enum Event {
        Started {
            id: u64,
        },
        #[default_deserializer]
        Unknown,
    }
    assert_eq!(Json.encode_to_string(&Event::Started { id: 1 }), r#"{"event":"started","id":1}"#);
    assert_eq!(Json.decode_from_string::<Event>(r#"{"event":"started","id":1}"#), Event::Started { id: 1 });
    assert_eq!(Json.decode_from_string::<Event>(r#"{"event":"later","what":[1]}"#), Event::Unknown);
    assert_eq!(Json.decode_from_string::<Event>(r#"{}"#), Event::Unknown);
    assert_eq!(Json.encode_to_string(&Event::Unknown), r#"{"event":"unknown"}"#);
    let e = Json.try_decode_from_string::<Event>(r#"{"event":1}"#).expect_err("a number");
    assert_eq!(e.path, "$.event");
}

#[test]
fn a_property_named_as_the_discriminator_cant_be_written() {
    #[derive(Serializable, Debug, PartialEq)]
    enum Clash {
        A {
            #[serial_name("type")]
            kind: String,
        },
        B,
    }
    let e = Json.try_encode_to_string(&Clash::A { kind: "x".into() }).expect_err("clash");
    assert!(e.to_string().contains("conflicts with JSON class discriminator 'type'"), "{e}");
    assert_eq!(Json.encode_to_string(&Clash::B), r#"{"type":"B"}"#);
    let other = Json::new(|j| j.class_discriminator = "#class".into());
    assert_eq!(other.encode_to_string(&Clash::A { kind: "x".into() }), r##"{"#class":"A","type":"x"}"##);
}

#[test]
fn a_sealed_enum_of_objects_is_written_as_objects() {
    #[derive(Serializable, Debug, PartialEq)]
    #[sealed]
    #[serial_names("kebab-case")]
    enum Command {
        GoHome,
        Stop,
    }
    assert_eq!(Json.encode_to_string(&Command::GoHome), r#"{"type":"go-home"}"#);
    assert_eq!(Json.decode_from_string::<Command>(r#"{"type":"stop"}"#), Command::Stop);
}

#[test]
fn encode_default_overrides_the_format() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Flags {
        #[default_value]
        #[encode_default]
        always: bool,
        #[default_value]
        #[encode_default(never)]
        never: bool,
        #[default_value]
        plain: bool,
    }
    let off = Flags { always: false, never: false, plain: false };
    assert_eq!(Json.encode_to_string(&off), r#"{"always":false}"#);
    let all = Json::new(|j| j.encode_defaults = true);
    assert_eq!(all.encode_to_string(&off), r#"{"always":false,"plain":false}"#);
    assert_eq!(
        all.encode_to_string(&Flags { always: true, never: true, plain: true }),
        r#"{"always":true,"never":true,"plain":true}"#
    );
    assert_eq!(Json.decode_from_string::<Flags>("{}"), off);
}

#[test]
fn transient_properties_are_neither_written_nor_read() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Cached {
        key: String,
        #[transient]
        hits: u32,
        #[transient]
        #[default_value(7)]
        size: u32,
    }
    assert_eq!(Json.encode_to_string(&Cached { key: "k".into(), hits: 5, size: 1 }), r#"{"key":"k"}"#);
    assert_eq!(Json.decode_from_string::<Cached>(r#"{"key":"k"}"#), Cached { key: "k".into(), hits: 0, size: 7 });
    // (one in the input is an unknown key, as kotlinx has it)
    assert!(Json.try_decode_from_string::<Cached>(r#"{"key":"k","hits":1}"#).is_err());
}

#[test]
fn alternative_names_are_read_too() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Renamed {
        #[json_names("title", "caption")]
        name: String,
    }
    assert_eq!(Json.decode_from_string::<Renamed>(r#"{"caption":"c"}"#).name, "c");
    assert_eq!(Json.encode_to_string(&Renamed { name: "n".into() }), r#"{"name":"n"}"#);
    let e = Json::new(|j| j.use_alternative_names = false).try_decode_from_string::<Renamed>(r#"{"title":"t"}"#);
    assert!(e.is_err());
}

#[test]
fn a_structs_own_default_gives_each_missing_field() {
    #[derive(Serializable, Debug, PartialEq)]
    #[default_value]
    struct Config {
        port: u16,
        host: String,
    }
    impl Default for Config {
        fn default() -> Config {
            Config { port: 8080, host: "localhost".into() }
        }
    }
    assert_eq!(Json.decode_from_string::<Config>(r#"{"host":"h"}"#), Config { port: 8080, host: "h".into() });
    assert_eq!(Json.encode_to_string(&Config::default()), "{}");
    assert_eq!(Json.encode_to_string(&Config { port: 1, host: "localhost".into() }), r#"{"port":1}"#);
}

#[test]
fn a_value_class_is_its_field_and_an_object_is_an_empty_object() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Id(String);
    #[derive(Serializable, Debug, PartialEq)]
    struct Nothing;
    #[derive(Serializable, Debug, PartialEq)]
    #[serial_names("camelCase")]
    struct Holder {
        the_id: Id,
        maybe_id: Option<Id>,
        nothing: Nothing,
    }
    let h = Holder { the_id: Id("a".into()), maybe_id: None, nothing: Nothing };
    let text = Json.encode_to_string(&h);
    assert_eq!(text, r#"{"theId":"a","maybeId":null,"nothing":{}}"#);
    assert_eq!(Json.decode_from_string::<Holder>(&text), h);
}

#[test]
fn generic_types_take_serializable_parameters() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Page<T> {
        items: Vec<T>,
        #[default_value]
        next: Option<T>,
    }
    let p = Page { items: vec![1, 2], next: Some(3) };
    assert_eq!(Json.encode_to_string(&p), r#"{"items":[1,2],"next":3}"#);
    assert_eq!(Json.decode_from_string::<Page<i32>>(r#"{"items":[]}"#), Page { items: vec![], next: None });
}

#[test]
fn collections_and_maps_are_kotlinxs() {
    let mut map = BTreeMap::new();
    map.insert(2_u32, vec!["b".to_string()]);
    map.insert(10, vec![]);
    let text = Json.encode_to_string(&map);
    assert_eq!(text, r#"{"2":["b"],"10":[]}"#);
    assert_eq!(Json.decode_from_string::<BTreeMap<u32, Vec<String>>>(&text), map);
    let by_color: HashMap<Color, bool> = Json.decode_from_string(r#"{"red":true}"#);
    assert_eq!(by_color.get(&Color::Red), Some(&true));
    assert_eq!(Json.encode_to_string(&by_color), r#"{"red":true}"#);
    let e = Json.try_decode_from_string::<BTreeMap<u8, i32>>(r#"{"300":1}"#).expect_err("300");
    assert_eq!(e.path, "$.300");
    let e = Json.try_encode_to_string(&BTreeMap::from([(vec![1], 1)])).expect_err("a list key");
    assert!(e.to_string().contains("can't be used in JSON as a key in the map"), "{e}");
    let set: BTreeSet<char> = Json.decode_from_string(r#"["b","a","b"]"#);
    assert_eq!(Json.encode_to_string(&set), r#"["a","b"]"#);
    let arr: [u8; 3] = Json.decode_from_string("[1,2,3]");
    assert_eq!(arr, [1, 2, 3]);
    assert!(Json.try_decode_from_string::<[u8; 2]>("[1,2,3]").is_err());
    let deque: VecDeque<Rc<Box<bool>>> = Json.decode_from_string("[true]");
    assert_eq!(Json.encode_to_string(&deque), "[true]");
}

#[test]
fn elements_are_written_and_read_as_they_are() {
    #[derive(Serializable, Debug, PartialEq)]
    struct Envelope {
        kind: String,
        body: JsonElement,
        meta: Option<JsonObject>,
        list: JsonArray,
        p: JsonPrimitive,
    }
    let text = r#"{"kind":"x","body":{"a":[1,2.50,"s"],"b":null},"meta":null,"list":[],"p":12345678901234567890}"#;
    let e: Envelope = Json.decode_from_string(text);
    assert_eq!(e.body.json_object().get("a").unwrap().json_array().len(), 3);
    assert_eq!(Json.encode_to_string(&e), text);
    assert_eq!(e.meta, None);
    assert!(Json.try_decode_from_string::<Envelope>(r#"{"kind":"x","body":1,"meta":1,"list":[],"p":1}"#).is_err());
    let element = Json.encode_to_json_element(&e);
    assert_eq!(Json.decode_from_json_element::<Envelope>(&element), e);
    assert_eq!(JsonNull, Json.encode_to_json_element(&None::<i32>));
}

#[test]
fn an_element_is_read_as_a_type_with_its_paths_in_errors() {
    let element = Json.parse_to_json_element(r#"{"name":"a","lang":3}"#);
    let e = Json.try_decode_from_json_element::<Project>(&element).expect_err("3");
    assert_eq!((e.line, e.path.as_str()), (0, "$.lang"));
    assert_eq!(
        e.message(),
        "Expected a string, but had JsonPrimitive 3 instead at path: $.lang\nJSON input: {\"name\":\"a\",\"lang\":3}"
    );
}

#[test]
fn pretty_printing_and_the_configuration_are_the_formats() {
    let pretty = Json::new(|j| {
        j.pretty_print = true;
        j.pretty_print_indent = "  ".into();
        j.encode_defaults = true;
    });
    assert_eq!(
        pretty.encode_to_string(&Project { name: "n".into(), language: "l".into() }),
        "{\n  \"name\": \"n\",\n  \"lang\": \"l\"\n}"
    );
    let c = pretty.configuration();
    assert!(c.pretty_print && c.encode_defaults && c.explicit_nulls && !c.ignore_unknown_keys);
    assert_eq!(c.class_discriminator, "type");
    let derived = Json::with_base(&pretty, |j| j.ignore_unknown_keys = true);
    assert!(derived.configuration().ignore_unknown_keys && derived.configuration().pretty_print);
    assert_eq!(Json::Default.configuration(), Json.configuration());
}

/// A type written by hand (kotlinx's custom `KSerializer`): a version as `"1.2"`.
#[derive(Debug, PartialEq)]
struct Version(u32, u32);

impl Serializable for Version {
    fn serialize(&self, encoder: &mut JsonEncoder<'_>) -> Result<JsonElement, SerializationException> {
        encoder.encode(&format!("{}.{}", self.0, self.1))
    }
    fn deserialize(decoder: &mut JsonDecoder<'_>, element: &JsonElement) -> Result<Version, SerializationException> {
        let text: String = decoder.decode(element)?;
        let (a, b) = text.split_once('.').ok_or_else(|| decoder.error(format!("'{text}' isn't a version")))?;
        Ok(Version(
            a.parse().map_err(|_| SerializationException::new("bad major"))?,
            b.parse().map_err(|_| decoder.error("bad minor"))?,
        ))
    }
}

#[test]
fn a_serializer_of_ones_own_is_given_the_place() {
    #[derive(Serializable, Debug, PartialEq)]
    struct App {
        versions: Vec<Version>,
    }
    let app: App = Json.decode_from_string(r#"{"versions":["1.2","3.4"]}"#);
    assert_eq!(app.versions, [Version(1, 2), Version(3, 4)]);
    assert_eq!(Json.encode_to_string(&app), r#"{"versions":["1.2","3.4"]}"#);
    let e = Json.try_decode_from_string::<App>(r#"{"versions":["1.2","x"]}"#).expect_err("x");
    assert_eq!((e.reason.as_str(), e.path.as_str()), ("'x' isn't a version", "$.versions[1]"));
    // (an exception made without a place has the place it surfaced at)
    let e = Json.try_decode_from_string::<App>(r#"{"versions":["a.1"]}"#).expect_err("a");
    assert_eq!((e.reason.as_str(), e.path.as_str()), ("bad major", "$.versions[0]"));
}

#[test]
#[should_panic(expected = "SerializationException: Unexpected JSON token at offset 0: Field 'name' is required")]
fn decoding_panics_with_kotlinxs_exception() {
    Json.decode_from_string::<Project>("{}");
}

/// (stage 20) A Kotlin-syntax type's floats (`#[kotlin_floats]`): as Kotlin writes them, kotlinx on the JVM, in its
/// lists and nested values too; a type without it inside one keeps serde_json's.
#[derive(Serializable, Debug, Clone, PartialEq)]
#[kotlin_floats]
struct Reading {
    big: f64,
    small: f64,
    f: f32,
    list: Vec<f64>,
    inner: Plain,
}

#[derive(Serializable, Debug, Clone, PartialEq)]
struct Plain {
    x: f64,
}

#[test]
fn a_kotlin_types_floats_are_kotlins_text() {
    let r = Reading { big: 1e16, small: 0.00001, f: 1e10, list: vec![123456789.0, 0.5], inner: Plain { x: 1e16 } };
    let text = Json.encode_to_string(&r);
    assert_eq!(text, r#"{"big":1.0E16,"small":1.0E-5,"f":1.0E10,"list":[1.23456789E8,0.5],"inner":{"x":1.0E16}}"#);
    assert_eq!(Json.decode_from_string::<Reading>(&text), r);
    // (outside it, serde_json's)
    assert_eq!(Json.encode_to_string(&Plain { x: 1e16 }), r#"{"x":1e+16}"#);
    assert_eq!(Json.encode_to_string(&(vec![r.clone()], 1e16).1), "1e+16");
}

/// (stage 20) The Kotlin syntax's collections: `setOf`, `mapOf`, `mutableListOf`, `mutableSetOf`, `mutableMapOf`, in
/// their order.
#[test]
fn kotlins_collections_are_arrays_and_objects_in_their_order() {
    use kompoz_runtime::kt::{KtMap, KtSet, MutableList, MutableMap, MutableSet};
    let set: KtSet<String> = ["b", "a"].into_iter().map(String::from).collect();
    assert_eq!(Json.encode_to_string(&set), r#"["b","a"]"#);
    assert_eq!(Json.decode_from_string::<KtSet<String>>(r#"["b","a","b"]"#), set);
    let map: KtMap<String, i32> = [("z".to_string(), 1), ("a".to_string(), 2)].into_iter().collect();
    assert_eq!(Json.encode_to_string(&map), r#"{"z":1,"a":2}"#);
    assert_eq!(Json.decode_from_string::<KtMap<String, i32>>(r#"{"z":1,"a":2}"#), map);
    let list: MutableList<i32> = vec![3, 1].into();
    assert_eq!(Json.encode_to_string(&list), "[3,1]");
    assert_eq!(Json.decode_from_string::<MutableList<i32>>("[3,1]"), list);
    let mset: MutableSet<i32> = [2, 1].into_iter().collect();
    assert_eq!(Json.encode_to_string(&mset), "[2,1]");
    assert_eq!(Json.decode_from_string::<MutableSet<i32>>("[2,1]"), mset);
    let mmap: MutableMap<i32, bool> = [(2, true), (1, false)].into_iter().collect();
    assert_eq!(Json.encode_to_string(&mmap), r#"{"2":true,"1":false}"#);
    assert_eq!(Json.decode_from_string::<MutableMap<i32, bool>>(r#"{"2":true,"1":false}"#), mmap);
}
