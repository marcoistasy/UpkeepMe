//! Tests for the small JSON parser in `json`. It is
//! only used for Scoop's `config.json` and
//! `manifest.json`, so it covers objects, arrays,
//! string escapes and malformed input, and refuses
//! anything it cannot parse instead of guessing.

use crate::json::{JsonValue, parse_json};

#[test]
fn objects_arrays_and_scalars_parse_by_key() {
    let value = parse_json(r#"{"version": "1.2.3", "count": 3, "ok": true, "none": null, "tags": ["a", "b"], "nested": {"root_path": "C:\\scoop"}}"#)
        .expect("valid JSON parses");
    assert_eq!(
        value.get("version").and_then(JsonValue::as_str),
        Some("1.2.3")
    );
    assert_eq!(value.get("count").and_then(JsonValue::as_number), Some("3"));
    assert_eq!(value.get("ok"), Some(&JsonValue::Bool(true)));
    assert_eq!(value.get("none"), Some(&JsonValue::Null));
    assert_eq!(
        value
            .get("tags")
            .and_then(JsonValue::as_array)
            .map(<[JsonValue]>::len),
        Some(2)
    );
    assert_eq!(
        value
            .get("nested")
            .and_then(|nested| nested.get("root_path"))
            .and_then(JsonValue::as_str),
        Some("C:\\scoop")
    );
    assert_eq!(value.get("missing"), None);
}

#[test]
fn string_escapes_and_unicode_are_decoded() {
    let value = parse_json(r#"{"name": "Caf\u00e9 \"quoted\" \n line"}"#).expect("escapes parse");
    assert_eq!(
        value.get("name").and_then(JsonValue::as_str),
        Some("Café \"quoted\" \n line")
    );
    // A surrogate pair becomes one character.
    let value = parse_json(r#"{"emoji": "\ud83d\ude00"}"#).expect("pair parses");
    assert_eq!(value.get("emoji").and_then(JsonValue::as_str), Some("😀"));
}

#[test]
fn whitespace_and_empty_containers_parse() {
    let value = parse_json("  {\n  \"items\" : [ ] , \"meta\" : { } \n}  ").expect("parses");
    assert_eq!(
        value
            .get("items")
            .and_then(JsonValue::as_array)
            .map(<[JsonValue]>::len),
        Some(0)
    );
    assert!(value.get("meta").is_some_and(JsonValue::is_object));
}

#[test]
fn malformed_json_is_an_error_not_a_partial_value() {
    for text in [
        "",
        "{",
        "{\"a\": }",
        "{\"a\": 1,}",
        "{'a': 1}",
        "{\"a\": 1} trailing",
        "\"unterminated",
        "{\"a\": tru}",
        "[1, 2",
    ] {
        assert!(parse_json(text).is_err(), "must reject {text:?}");
    }
}
