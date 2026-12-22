use serde_json::{Value, json};
use workshop_core::*;

fn base() -> Value {
    json!({
        "type":"object",
        "required":["ok"],
        "properties":{
            "ok":{"type":"boolean","default":true},
            "mode":{"type":"string","enum":["a","b"],"default":"a"},
            "api_key":{"type":"string","writeOnly":true}
        }
    })
}

#[test]
fn accepts_valid_schema() {
    assert!(validate_schema(&base(), TimeoutPolicy::AdoptDefault).is_ok());
}

#[test]
fn rejects_deep_nesting() {
    let schema = json!({"type":"object","properties":{"a":{"type":"object","properties":{
        "b":{"type":"object","properties":{"c":{"type":"string"}}}}}}});
    assert!(validate_schema(&schema, TimeoutPolicy::Hold).is_err());
    let shallow = json!({"type":"object","properties":{"a":{"type":"object","properties":{
        "b":{"type":"string"}}}}});
    assert!(validate_schema(&shallow, TimeoutPolicy::Hold).is_ok());
}

#[test]
fn rejects_property_bloat() {
    let mut props = serde_json::Map::new();
    for i in 0..7 {
        props.insert(format!("f{i}"), json!({"type":"string"}));
    }
    let schema = json!({"type":"object","properties":props});
    assert!(validate_schema(&schema, TimeoutPolicy::Hold).is_err());
    let nested = json!({"type":"object","properties":{
        "a":{"type":"object","properties":{"x":{"type":"string"},"y":{"type":"string"},"z":{"type":"string"},"w":{"type":"string"}}},
        "b":{"type":"object","properties":{"x":{"type":"string"},"y":{"type":"string"},"z":{"type":"string"}}}}});
    assert!(validate_schema(&nested, TimeoutPolicy::Hold).is_err());
}

#[test]
fn rejects_wide_enum_and_unknown_type() {
    let wide = json!({"type":"object","properties":{"a":{"type":"string","enum":[1,2,3,4,5,6,7]}}});
    assert!(validate_schema(&wide, TimeoutPolicy::Hold).is_err());
    let one_of = json!({"type":"object","properties":{"a":{"type":"string","oneOf":[
        {"const":"1"},{"const":"2"},{"const":"3"},{"const":"4"},{"const":"5"},{"const":"6"},{"const":"7"}]}}});
    assert!(validate_schema(&one_of, TimeoutPolicy::Hold).is_err());
    let array = json!({"type":"object","properties":{"a":{"type":"array"}}});
    assert!(validate_schema(&array, TimeoutPolicy::Hold).is_err());
}

#[test]
fn rejects_expression_when() {
    for when in [
        json!("payload.a == 1"),
        json!({"path":"$.a"}),
        json!({"path":"$.a","eq":1,"js":"x"}),
        json!({"path":"$..a","eq":1}),
        json!({"path":"$.a","in":1}),
    ] {
        let schema = json!({"type":"object","properties":{
            "a":{"type":"integer"},"b":{"type":"string","x-when":when}}});
        assert!(validate_schema(&schema, TimeoutPolicy::Hold).is_err());
    }
    let good = json!({"type":"object","properties":{
        "a":{"type":"integer"},"b":{"type":"string","x-when":{"path":"$.a","in":[1,2]}}}});
    assert!(validate_schema(&good, TimeoutPolicy::Hold).is_ok());
}

#[test]
fn adopt_default_requires_complete_default() {
    let schema = json!({"type":"object","required":["a"],"properties":{"a":{"type":"string"}}});
    assert!(validate_schema(&schema, TimeoutPolicy::Hold).is_ok());
    assert!(validate_schema(&schema, TimeoutPolicy::AdoptDefault).is_err());
    let patched = json!({"type":"object","required":["a"],"default":{"a":"x"},"properties":{"a":{"type":"string"}}});
    assert!(validate_schema(&patched, TimeoutPolicy::AdoptDefault).is_ok());
    assert_eq!(default_payload(&patched), Some(json!({"a":"x"})));
}

#[test]
fn parses_paths() {
    let want = vec!["a".to_string(), "b".to_string()];
    for expr in [
        "$.a.b",
        "$['a']['b']",
        "$[\"a\"][\"b\"]",
        "$.a['b']",
        "$['a'].b",
    ] {
        assert_eq!(parse_path(expr).unwrap(), want, "{expr}");
    }
    assert!(parse_path("$").unwrap().is_empty());
    for expr in ["a.b", "$.*", "$..a", "$[0]", "$.a[?(@.x)]", "$['']", "$.a."] {
        assert!(parse_path(expr).is_err(), "{expr}");
    }
}

#[test]
fn validates_payloads() {
    let schema = json!({"type":"object","required":["n","why"],"properties":{
        "n":{"type":"integer","minimum":1,"maximum":10,"multipleOf":1},
        "pick":{"type":"string","oneOf":[{"const":"x"},{"const":"y"}]},
        "why":{"type":"string","maxLength":3,"x-when":{"path":"$.n","ne":1}}}});
    assert!(validate_payload(&schema, &json!({"n":1})).is_ok());
    assert!(validate_payload(&schema, &json!({"n":2})).is_err());
    assert!(validate_payload(&schema, &json!({"n":2,"why":"abc"})).is_ok());
    assert!(validate_payload(&schema, &json!({"n":2,"why":"abcd"})).is_err());
    assert!(validate_payload(&schema, &json!({"n":11})).is_err());
    assert!(validate_payload(&schema, &json!({"n":1.5})).is_err());
    assert!(validate_payload(&schema, &json!({"n":1,"pick":"z"})).is_err());
    assert!(validate_payload(&schema, &json!({"n":1,"pick":"x"})).is_ok());
    assert!(validate_payload(&schema, &json!({"n":1,"extra":1})).is_err());
}

#[test]
fn splits_and_redacts_secrets() {
    let schema = json!({"type":"object","properties":{
        "name":{"type":"string"},
        "api_key":{"type":"string","writeOnly":true},
        "auth":{"type":"object","properties":{
            "token":{"type":"string","format":"secret"},"user":{"type":"string"}}}}});
    assert_eq!(secret_paths(&schema).len(), 2);
    let payload = json!({"name":"n","api_key":"sk-1","auth":{"token":"t0k","user":"u"}});
    let (redacted, plain, digests) = split_secrets(&schema, &payload);
    assert_eq!(redacted["api_key"], REDACTED);
    assert_eq!(redacted["auth"]["token"], REDACTED);
    assert_eq!(redacted["auth"]["user"], "u");
    assert_eq!(plain["$.api_key"], "sk-1");
    assert_eq!(plain["$.auth.token"], "t0k");
    assert!(digests["$.api_key"].starts_with("sha256:"));
    assert_eq!(digests["$.api_key"].len(), 7 + 64);
    assert!(!redacted.to_string().contains("sk-1"));

    assert_eq!(
        extract_redacted(&schema, &payload, Some("$.api_key")).unwrap(),
        REDACTED
    );
    assert_eq!(
        extract_redacted(&schema, &payload, Some("$['api_key']")).unwrap(),
        REDACTED
    );
    assert_eq!(
        extract_redacted(&schema, &payload, Some("$.auth.token")).unwrap(),
        REDACTED
    );
    assert_eq!(
        extract_redacted(&schema, &payload, Some("$.name")).unwrap(),
        "n"
    );
    let auth = extract_redacted(&schema, &payload, Some("$.auth")).unwrap();
    assert_eq!(auth, json!({"token":REDACTED,"user":"u"}));
    let whole = extract_redacted(&schema, &payload, None).unwrap();
    assert!(!whole.to_string().contains("t0k"));
    assert!(extract_redacted(&schema, &payload, Some("$.missing")).is_err());
}

#[test]
fn secret_object_hides_descendants() {
    let schema = json!({"type":"object","properties":{
        "vault":{"type":"object","writeOnly":true,"properties":{"a":{"type":"string"}}}}});
    let payload = json!({"vault":{"a":"x"}});
    assert_eq!(
        extract_redacted(&schema, &payload, Some("$.vault.a")).unwrap(),
        REDACTED
    );
    let (redacted, plain, _) = split_secrets(&schema, &payload);
    assert_eq!(redacted["vault"], REDACTED);
    assert_eq!(plain["$.vault"], json!({"a":"x"}));
}
