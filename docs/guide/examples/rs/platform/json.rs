use kompoz::prelude::*;

// One request of a local API that speaks a JSON object per line (Konrul's): built, written on one line; its answer
// read as elements — what is there, looked up by key, each value as the type it should be.
pub fn request_line(id: i32, method: &str, visible_only: bool) -> String {
    let request = build_json_object(|o| {
        o.put("id", id);
        o.put("method", method);
        o.put_json_object("params", |p| {
            p.put("visibleOnly", visible_only);
        });
    });
    request.to_string()
}

pub fn device_names(answer_line: &str) -> Vec<String> {
    let answer = Json.parse_to_json_element(answer_line).json_object();
    let Some(devices) = answer.get("result").map(|r| r.json_array()) else { return Vec::new() };
    devices
        .iter()
        .map(|d| d.json_object().get("name").map(|n| n.json_primitive().content()).unwrap_or_else(|| "?".into()))
        .collect()
}

// The same element written for people to read.
pub fn pretty(answer_line: &str) -> String {
    let answer = Json.parse_to_json_element(answer_line);
    Json::new(|j| j.pretty_print = true).encode_to_string_with(JsonElement::serializer(), &answer)
}
