use crate::TimeoutPolicy;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const REDACTED: &str = "[REDACTED]";
const MAX_DEPTH: usize = 2;
const MAX_PROPS: usize = 6;
const MAX_CHOICES: usize = 6;
const TYPES: [&str; 5] = ["boolean", "string", "number", "integer", "object"];
const WHEN_KEYS: [&str; 4] = ["path", "eq", "ne", "in"];

type Fail = Result<(), String>;

fn simple(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn segment(rest: &str) -> Result<(String, &str), String> {
    if let Some(tail) = rest.strip_prefix('.') {
        let end = tail.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
        let end = end.unwrap_or(tail.len());
        if end == 0 {
            return Err("invalid path segment".into());
        }
        return Ok((tail[..end].to_string(), &tail[end..]));
    }
    let tail = rest.strip_prefix('[').ok_or("invalid path syntax")?;
    let quote = tail
        .chars()
        .next()
        .filter(|c| *c == '\'' || *c == '"')
        .ok_or("only quoted keys are allowed in brackets")?;
    let body = &tail[1..];
    let close = body.find(quote).ok_or("unterminated quoted key")?;
    let key = &body[..close];
    if key.is_empty() || key.contains('\\') {
        return Err("invalid quoted key".into());
    }
    let after = body[close + 1..].strip_prefix(']').ok_or("missing ]")?;
    Ok((key.to_string(), after))
}

pub fn parse_path(expr: &str) -> Result<Vec<String>, String> {
    let mut rest = expr
        .trim()
        .strip_prefix('$')
        .ok_or("path must start with $")?;
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (key, tail) = segment(rest)?;
        out.push(key);
        rest = tail;
    }
    Ok(out)
}

pub fn canonical_path(path: &[String]) -> String {
    let mut out = String::from("$");
    for key in path {
        if simple(key) {
            out.push('.');
            out.push_str(key);
        } else {
            out.push_str(&format!("['{key}']"));
        }
    }
    out
}

fn at<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(root, |node, key| node.get(key))
}

fn kind(prop: &Value) -> Option<&str> {
    prop.get("type").and_then(Value::as_str)
}

fn is_object(prop: &Value) -> bool {
    kind(prop) == Some("object")
}

fn props(schema: &Value) -> Option<&Map<String, Value>> {
    schema.get("properties").and_then(Value::as_object)
}

fn entries(schema: &Value) -> impl Iterator<Item = (&String, &Value)> {
    props(schema).into_iter().flat_map(|m| m.iter())
}

pub fn is_secret_prop(prop: &Value) -> bool {
    prop.get("writeOnly") == Some(&Value::Bool(true))
        || prop.get("format").and_then(Value::as_str) == Some("secret")
}

fn check_when(when: &Value) -> Fail {
    let map = when.as_object().ok_or("x-when must be an object")?;
    if let Some(bad) = map.keys().find(|k| !WHEN_KEYS.contains(&k.as_str())) {
        return Err(format!("x-when has unsupported key {bad}"));
    }
    let path = map
        .get("path")
        .and_then(Value::as_str)
        .ok_or("x-when requires string path")?;
    if parse_path(path)?.is_empty() {
        return Err("x-when path cannot be root".into());
    }
    if !["eq", "ne", "in"].iter().any(|k| map.contains_key(*k)) {
        return Err("x-when needs eq, ne or in".into());
    }
    if map.get("in").is_some_and(|v| !v.is_array()) {
        return Err("x-when in must be an array".into());
    }
    Ok(())
}

fn check_choices(name: &str, prop: &Value) -> Fail {
    if let Some(list) = prop.get("enum") {
        let list = list
            .as_array()
            .ok_or(format!("{name}: enum must be an array"))?;
        if list.is_empty() || list.len() > MAX_CHOICES {
            return Err(format!("{name}: enum must have 1..={MAX_CHOICES} values"));
        }
    }
    let Some(list) = prop.get("oneOf") else {
        return Ok(());
    };
    let list = list
        .as_array()
        .ok_or(format!("{name}: oneOf must be an array"))?;
    if list.is_empty() || list.len() > MAX_CHOICES {
        return Err(format!("{name}: oneOf must have 1..={MAX_CHOICES} values"));
    }
    if list.iter().any(|v| v.get("const").is_none()) {
        return Err(format!("{name}: oneOf entries need const"));
    }
    Ok(())
}

fn check_prop(name: &str, prop: &Value, depth: usize, leaves: &mut usize) -> Fail {
    let tag = kind(prop).ok_or(format!("{name}: missing type"))?;
    if !TYPES.contains(&tag) {
        return Err(format!("{name}: unsupported type {tag}"));
    }
    if let Some(when) = prop.get("x-when") {
        check_when(when).map_err(|e| format!("{name}: {e}"))?;
    }
    check_choices(name, prop)?;
    if tag != "object" {
        *leaves += 1;
        return Ok(());
    }
    if depth + 1 > MAX_DEPTH {
        return Err(format!("{name}: nesting deeper than {MAX_DEPTH} levels"));
    }
    check_object(prop, depth + 1, leaves)
}

fn check_object(schema: &Value, depth: usize, leaves: &mut usize) -> Fail {
    let map = props(schema).ok_or("object requires properties")?;
    if map.is_empty() || map.len() > MAX_PROPS {
        return Err(format!("object must have 1..={MAX_PROPS} properties"));
    }
    if let Some(required) = schema.get("required") {
        let list = required.as_array().ok_or("required must be an array")?;
        let known = |v: &Value| v.as_str().is_some_and(|k| map.contains_key(k));
        if !list.iter().all(known) {
            return Err("required names must exist in properties".into());
        }
    }
    for (name, prop) in map {
        check_prop(name, prop, depth, leaves)?;
    }
    Ok(())
}

pub fn validate_schema(schema: &Value, on_timeout: TimeoutPolicy) -> Fail {
    if !is_object(schema) {
        return Err("root type must be object".into());
    }
    let mut leaves = 0;
    check_object(schema, 1, &mut leaves)?;
    if leaves > MAX_PROPS {
        return Err(format!("at most {MAX_PROPS} fields in total"));
    }
    if on_timeout != TimeoutPolicy::AdoptDefault {
        return Ok(());
    }
    let def = default_payload(schema).ok_or("adopt_default needs an object default")?;
    validate_payload(schema, &def).map_err(|e| format!("default payload is not complete: {e}"))
}

fn merge_default(prop: &Value, current: Option<Value>) -> Option<Value> {
    if !is_object(prop) {
        return current.or_else(|| prop.get("default").cloned());
    }
    let seed = match current.or_else(|| prop.get("default").cloned()) {
        Some(Value::Object(m)) => m,
        Some(other) => return Some(other),
        None => Map::new(),
    };
    let filled = fill(prop, seed);
    (!filled.is_empty()).then_some(Value::Object(filled))
}

fn fill(schema: &Value, mut base: Map<String, Value>) -> Map<String, Value> {
    for (key, prop) in entries(schema) {
        let current = base.remove(key);
        if let Some(value) = merge_default(prop, current) {
            base.insert(key.clone(), value);
        }
    }
    base
}

pub fn default_payload(schema: &Value) -> Option<Value> {
    let base = match schema.get("default") {
        Some(Value::Object(m)) => m.clone(),
        Some(_) => return None,
        None => Map::new(),
    };
    Some(Value::Object(fill(schema, base)))
}

pub fn eval_when(when: Option<&Value>, root: &Value) -> bool {
    let Some(when) = when else {
        return true;
    };
    let path = when
        .get("path")
        .and_then(Value::as_str)
        .and_then(|p| parse_path(p).ok());
    let Some(path) = path else {
        return false;
    };
    let actual = at(root, &path).unwrap_or(&Value::Null);
    let eq = when.get("eq").is_none_or(|v| v == actual);
    let ne = when.get("ne").is_none_or(|v| v != actual);
    let within = when
        .get("in")
        .and_then(Value::as_array)
        .is_none_or(|list| list.contains(actual));
    eq && ne && within
}

fn check_number(path: &str, prop: &Value, value: f64) -> Fail {
    if prop
        .get("minimum")
        .and_then(Value::as_f64)
        .is_some_and(|m| value < m)
    {
        return Err(format!("{path}: below minimum"));
    }
    if prop
        .get("maximum")
        .and_then(Value::as_f64)
        .is_some_and(|m| value > m)
    {
        return Err(format!("{path}: above maximum"));
    }
    let step = prop.get("multipleOf").and_then(Value::as_f64);
    if step.is_some_and(|m| m > 0.0 && ((value / m) - (value / m).round()).abs() > 1e-9) {
        return Err(format!("{path}: not a multiple of step"));
    }
    Ok(())
}

fn check_choice_value(path: &str, prop: &Value, value: &Value) -> Fail {
    if let Some(list) = prop.get("enum").and_then(Value::as_array) {
        if !list.contains(value) {
            return Err(format!("{path}: value not in enum"));
        }
    }
    let Some(list) = prop.get("oneOf").and_then(Value::as_array) else {
        return Ok(());
    };
    if list.iter().any(|v| v.get("const") == Some(value)) {
        return Ok(());
    }
    Err(format!("{path}: value not in oneOf"))
}

fn check_value(path: &str, prop: &Value, value: &Value, root: &Value) -> Fail {
    let tag = kind(prop).unwrap_or_default();
    let wrong = || format!("{path}: expected {tag}");
    match tag {
        "boolean" => value.as_bool().map(|_| ()).ok_or_else(wrong)?,
        "string" => {
            let text = value.as_str().ok_or_else(wrong)?;
            let cap = prop.get("maxLength").and_then(Value::as_u64);
            if cap.is_some_and(|c| text.chars().count() as u64 > c) {
                return Err(format!("{path}: longer than maxLength"));
            }
        }
        "number" => check_number(path, prop, value.as_f64().ok_or_else(wrong)?)?,
        "integer" => {
            if !(value.is_i64() || value.is_u64()) {
                return Err(wrong());
            }
            check_number(path, prop, value.as_f64().unwrap_or_default())?;
        }
        "object" => return check_data(path, prop, value, root),
        _ => return Err(wrong()),
    }
    check_choice_value(path, prop, value)
}

fn check_data(prefix: &str, schema: &Value, data: &Value, root: &Value) -> Fail {
    let map = data
        .as_object()
        .ok_or_else(|| format!("{prefix}: expected object"))?;
    let known = props(schema).ok_or("object requires properties")?;
    if let Some(key) = map.keys().find(|k| !known.contains_key(*k)) {
        return Err(format!("{prefix}.{key}: unknown field"));
    }
    let required = schema.get("required").and_then(Value::as_array);
    for name in required.into_iter().flatten().filter_map(Value::as_str) {
        let visible = known
            .get(name)
            .is_some_and(|p| eval_when(p.get("x-when"), root));
        if visible && !map.contains_key(name) {
            return Err(format!("{prefix}.{name}: required"));
        }
    }
    for (key, value) in map {
        check_value(&format!("{prefix}.{key}"), &known[key], value, root)?;
    }
    Ok(())
}

pub fn validate_payload(schema: &Value, payload: &Value) -> Fail {
    check_data("$", schema, payload, payload)
}

#[derive(Default)]
struct Sink {
    plain: BTreeMap<String, Value>,
    digests: BTreeMap<String, String>,
}

fn digest(value: &Value) -> String {
    let raw = match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    format!("sha256:{}", hex::encode(Sha256::digest(raw.as_bytes())))
}

fn collect(path: &[String], value: &Value, sink: &mut Sink) {
    let key = canonical_path(path);
    sink.digests.insert(key.clone(), digest(value));
    sink.plain.insert(key, value.clone());
}

fn walk(schema: &Value, payload: &Value, path: &mut Vec<String>, sink: &mut Sink) -> Value {
    let (Some(known), Some(map)) = (props(schema), payload.as_object()) else {
        return payload.clone();
    };
    let mut out = Map::new();
    for (key, value) in map {
        let Some(prop) = known.get(key) else {
            out.insert(key.clone(), value.clone());
            continue;
        };
        path.push(key.clone());
        let next = if is_secret_prop(prop) {
            collect(path, value, sink);
            Value::String(REDACTED.into())
        } else if is_object(prop) {
            walk(prop, value, path, sink)
        } else {
            value.clone()
        };
        path.pop();
        out.insert(key.clone(), next);
    }
    Value::Object(out)
}

pub fn split_secrets(
    schema: &Value,
    payload: &Value,
) -> (Value, BTreeMap<String, Value>, BTreeMap<String, String>) {
    let mut sink = Sink::default();
    let redacted = walk(schema, payload, &mut Vec::new(), &mut sink);
    (redacted, sink.plain, sink.digests)
}

fn gather(schema: &Value, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    for (key, prop) in entries(schema) {
        path.push(key.clone());
        if is_secret_prop(prop) {
            out.push(path.clone());
        } else if is_object(prop) {
            gather(prop, path, out);
        }
        path.pop();
    }
}

pub fn secret_paths(schema: &Value) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    gather(schema, &mut Vec::new(), &mut out);
    out
}

pub fn extract_redacted(
    schema: &Value,
    payload: &Value,
    expr: Option<&str>,
) -> Result<Value, String> {
    let (redacted, _, _) = split_secrets(schema, payload);
    let Some(expr) = expr else {
        return Ok(redacted);
    };
    let path = parse_path(expr)?;
    if secret_paths(schema).iter().any(|s| path.starts_with(s)) {
        return Ok(Value::String(REDACTED.into()));
    }
    at(&redacted, &path)
        .cloned()
        .ok_or_else(|| format!("path not found: {expr}"))
}
