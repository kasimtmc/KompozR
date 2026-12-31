//! (stage 20) The Kotlin syntax's `@Serializable` classes on kompoz-json's typed JSON (kr/serializable.kr): data
//! classes, enum classes, sealed classes and interfaces, a plain class, objects, `Json { … }`'s settings, Kotlin's
//! float text, a `SerializationException` caught. The file is Kotlin as kotlinc compiles it, and each text expected
//! here is what kotlinx.serialization-json 1.11.0 wrote for it (Kotlin 2.4.21 on the JVM, the file run with a `main`
//! printing each function's result): the same JSON byte for byte, the same values read back.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::json::{Json, JsonElement, Serializable};
use kompoz::prelude::*;

kompoz_file!("tests/kr/serializable.kr");

fn lines(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

fn data_classes_as_kotlinx_writes_them() {
    assert_eq!(
        lines(&users()),
        [
            r#"{"id":1,"name":"Ada","tags":["a","b"],"visits":3,"scores":{"x":1,"y":2},"roles":["admin"]}"#,
            "true",
            "3",
            "User(id=2, name=Bob, email=null, tags=[], status=ACTIVE, cached=7, visits=0, ratio=0.5, scores={}, roles=[])",
            r#"{"id":2,"name":"Bob","e_mail":null,"tags":[],"status":"ACTIVE","visits":0,"ratio":0.5,"scores":{},"roles":[]}"#,
            r#"{"id":2,"name":"Bob"}"#,
            r#"{"id":3,"name":"Cy","e_mail":"c@x","status":"on_hold","ratio":2.0}"#,
            r#"[{"id":2,"name":"Bob"},{"id":3,"name":"Cy","e_mail":"c@x","status":"on_hold","ratio":2.0}]"#,
        ]
    );
}

fn sealed_classes_as_kotlinx_writes_them() {
    let pretty_text = "{\n    \"title\": \"p\",\n    \"shapes\": [\n        {\n            \"type\": \"Shape.Empty\"\n        }\n    ],\n    \"last\": {\n        \"type\": \"Event.Click\",\n        \"x\": 1,\n        \"y\": 2\n    }\n}";
    let got = shapes();
    let (head, tail) = got.split_once("\n{\n").expect("the pretty text last");
    assert_eq!(
        lines(head),
        [
            r#"{"title":"d","shapes":[{"type":"circle","radius":1.5},{"type":"Shape.Rect","w":2,"h":3},{"type":"Shape.Empty"}],"last":{"type":"Event.Click","x":4},"tier":"paid"}"#,
            "true",
            r#"{"type":"Shape.Rect","w":1,"h":2}"#,
            "Circle(radius=2.0)",
            r#"{"kind":"Command.Go","to":"home"}"#,
            r#"{"kind":"Command.Stop"}"#,
            "Go(to=x)",
            r#"{"type":"Event.Close"}"#,
            r#"{"title":"e","shapes":[],"last":null,"tier":"FREE"}"#,
        ]
    );
    assert_eq!(format!("{{\n{tail}"), pretty_text);
}

fn floats_as_kotlin_writes_them() {
    assert_eq!(
        lines(&floats()),
        [
            r#"{"big":1.0E16,"small":1.0E-5,"f":0.1,"n":null}"#,
            r#"{"big":1.23456789E8,"small":0.001,"f":1.0E10,"n":2.5}"#,
            "true",
            "Wide(big=100.0, small=-0.0, f=3.0, n=null)",
        ]
    );
}

fn plain_classes_objects_and_enums() {
    assert_eq!(
        lines(&others()),
        [
            r#"{"owner":"Ada","balance":5}"#,
            "Account(Ada, 5)",
            "Account(Bob, 0)",
            r#"{"owner":"Cy"}"#,
            "{}",
            r#""on_hold""#,
            "PAID",
            r#"["FREE","paid"]"#,
        ]
    );
}

fn what_kotlinx_refuses_is_a_serialization_exception() {
    assert_eq!(
        lines(&failures()),
        [
            "unknown key",
            "a",
            "missing name",
            "User(id=1, name=a, email=null, tags=[], status=ACTIVE, cached=7, visits=0, ratio=0.5, scores={}, roles=[])",
            "no star",
        ]
    );
}

/// The Kotlin syntax's classes from Rust: kompoz-json's `Serializable`, a value read back made by its constructor.
fn the_classes_are_kompoz_json_s_serializable_types() {
    fn element<T: Serializable>(v: &T) -> JsonElement {
        Json.encode_to_json_element(v)
    }
    let shape: Shape = ShapeRect(4, 5).into();
    assert_eq!(element(&shape).to_string(), r#"{"type":"Shape.Rect","w":4,"h":5}"#);
    let back: Shape = Json.decode_from_string(r#"{"type":"Shape.Empty"}"#);
    assert_eq!(back, Shape::from(ShapeEmpty::__kz_object()));
    let account: Account = Json.decode_from_string(r#"{"owner":"Dee","balance":9}"#);
    assert_eq!((account.owner(), account.balance()), ("Dee".to_string(), 9));
    // (the `var` read back is a cell of its own)
    let user: User = Json.decode_from_string(r#"{"id":5,"name":"Eve","visits":1}"#);
    let copy = user.clone();
    user.set_visits(2);
    assert_eq!((copy.visits(), user.cached()), (2, 7));
    assert_eq!(Json.encode_to_string(&vec![Status::ACTIVE, Status::ON_HOLD]), r#"["ACTIVE","on_hold"]"#);
}

fn main() {
    common::run(&[
        ("data_classes_as_kotlinx_writes_them", data_classes_as_kotlinx_writes_them),
        ("sealed_classes_as_kotlinx_writes_them", sealed_classes_as_kotlinx_writes_them),
        ("floats_as_kotlin_writes_them", floats_as_kotlin_writes_them),
        ("plain_classes_objects_and_enums", plain_classes_objects_and_enums),
        ("what_kotlinx_refuses_is_a_serialization_exception", what_kotlinx_refuses_is_a_serialization_exception),
        ("the_classes_are_kompoz_json_s_serializable_types", the_classes_are_kompoz_json_s_serializable_types),
    ]);
}
