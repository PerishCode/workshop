use serde_json::Value;

pub fn flatten_message(msg_type: &str, raw_content: &str) -> String {
    let trimmed = raw_content.trim();
    if trimmed.is_empty() {
        return fallback_label(msg_type);
    }
    let parsed: Value = match serde_json::from_str(trimmed) {
        Ok(value) => value,
        Err(_) => return plain_or_label(msg_type, trimmed),
    };
    flatten_value(msg_type, &parsed)
}

pub fn flatten_value(msg_type: &str, value: &Value) -> String {
    match msg_type {
        "text" => non_empty_str(value.get("text")).unwrap_or_default(),
        "post" => flatten_post(value),
        "interactive" => flatten_card(value),
        "image" => tagged_key("image", value, &["image_key", "key"]),
        "file" => tagged_key("file", value, &["file_name", "name", "file_key"]),
        "audio" => flatten_audio(value),
        "media" => tagged_key("media", value, &["file_name", "name", "file_key"]),
        "sticker" => tagged_key("sticker", value, &["file_key", "key"]),
        "merge_forward" => "[merge_forward]".into(),
        _ => non_empty_str(value.get("text")).unwrap_or_else(|| fallback_label(msg_type)),
    }
}

fn plain_or_label(msg_type: &str, raw: &str) -> String {
    if msg_type == "text" || msg_type.is_empty() {
        raw.to_string()
    } else {
        format!("[{msg_type}] {raw}")
    }
}

fn fallback_label(msg_type: &str) -> String {
    let kind = if msg_type.is_empty() {
        "message"
    } else {
        msg_type
    };
    format!("[{kind}]")
}

fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn tagged_key(kind: &str, value: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(found) = non_empty_str(value.get(*key)) {
            return format!("[{kind}: {found}]");
        }
    }
    format!("[{kind}]")
}

fn flatten_audio(value: &Value) -> String {
    if let Some(ms) = value.get("duration").and_then(Value::as_u64) {
        let secs = ms.div_ceil(1000);
        return format!("[audio: {secs}s]");
    }
    tagged_key("audio", value, &["file_key", "key"])
}

fn unwrap_post(value: &Value) -> &Value {
    if value.get("content").is_some() || value.get("title").is_some() {
        return value;
    }
    for locale in ["zh_cn", "en_us", "ja_jp"] {
        if let Some(inner) = value.get(locale) {
            return inner;
        }
    }
    value
        .as_object()
        .and_then(|map| map.values().find(|v| v.get("content").is_some()))
        .unwrap_or(value)
}

fn flatten_post(value: &Value) -> String {
    let post = unwrap_post(value);
    let mut lines = Vec::new();
    if let Some(title) = non_empty_str(post.get("title")) {
        lines.push(format!("# {title}"));
    }
    if let Some(paragraphs) = post.get("content").and_then(Value::as_array) {
        for para in paragraphs {
            let line = flatten_paragraph(para);
            if !line.trim().is_empty() {
                lines.push(line);
            }
        }
    }
    if lines.is_empty() {
        "[post]".into()
    } else {
        lines.join("\n")
    }
}

fn flatten_paragraph(value: &Value) -> String {
    let Some(items) = value.as_array() else {
        return flatten_post_node(value);
    };
    items
        .iter()
        .map(flatten_post_node)
        .collect::<Vec<_>>()
        .join("")
}

fn flatten_post_node(node: &Value) -> String {
    let tag = node.get("tag").and_then(Value::as_str).unwrap_or("");
    match tag {
        "text" => node
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .into(),
        "a" => flatten_link(node),
        "at" => flatten_at(node),
        "img" => tagged_key("image", node, &["image_key", "key"]),
        "media" => tagged_key("media", node, &["file_name", "name", "file_key"]),
        "code_block" => flatten_code(node),
        "md" => non_empty_str(node.get("text"))
            .or_else(|| non_empty_str(node.get("content")))
            .unwrap_or_default(),
        "emotion" => flatten_emotion(node),
        "hr" => "---".into(),
        _ => node
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .into(),
    }
}

fn flatten_link(node: &Value) -> String {
    let text = non_empty_str(node.get("text")).unwrap_or_default();
    match non_empty_str(node.get("href")) {
        Some(href) if !text.is_empty() => format!("[{text}]({href})"),
        Some(href) => href,
        None => text,
    }
}

fn flatten_at(node: &Value) -> String {
    let name = non_empty_str(node.get("user_name"))
        .or_else(|| non_empty_str(node.get("name")))
        .or_else(|| non_empty_str(node.get("user_id")));
    match name {
        Some(v) if v.starts_with('@') => v,
        Some(v) => format!("@{v}"),
        None => "@user".into(),
    }
}

fn flatten_code(node: &Value) -> String {
    let lang = non_empty_str(node.get("language")).unwrap_or_default();
    let code = node.get("text").and_then(Value::as_str).unwrap_or_default();
    format!("```{lang}\n{code}\n```")
}

fn flatten_emotion(node: &Value) -> String {
    match non_empty_str(node.get("emoji_type")) {
        Some(emoji) => format!("[{emoji}]"),
        None => "[emoji]".into(),
    }
}

fn card_text_of(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(s) = non_empty_str(Some(value)) {
        return Some(s);
    }
    for key in ["content", "text", "plain_text", "lark_md"] {
        if let Some(s) = non_empty_str(value.get(key)) {
            return Some(s);
        }
    }
    None
}

fn flatten_card(card: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(title) = card_text_of(card.pointer("/header/title")) {
        parts.push(format!("# {title}"));
    }
    if let Some(elements) = card
        .pointer("/body/elements")
        .or_else(|| card.get("elements"))
        .and_then(Value::as_array)
    {
        for el in elements {
            collect_card_element(el, &mut parts);
        }
    }
    if parts.is_empty() {
        "[card]".into()
    } else {
        parts.join("\n")
    }
}

fn collect_card_element(el: &Value, parts: &mut Vec<String>) {
    let tag = el.get("tag").and_then(Value::as_str).unwrap_or("");
    match tag {
        "markdown" | "plain_text" | "lark_md" => {
            push_if_non_empty(parts, el.get("content").or_else(|| el.get("text")));
        }
        "div" => collect_div(el, parts),
        "collapsible_panel" => {
            if let Some(title) = card_text_of(el.pointer("/header/title")) {
                parts.push(title);
            }
            collect_nested(el, parts);
        }
        "note" | "action" | "column_set" | "column" | "interactive_container" => {
            collect_nested(el, parts);
        }
        "button" => {
            if let Some(label) = card_text_of(el.get("text")) {
                parts.push(format!("[button: {label}]"));
            }
        }
        "img" | "image" | "hr" | "config" => {}
        _ => collect_nested(el, parts),
    }
}

fn collect_div(el: &Value, parts: &mut Vec<String>) {
    if let Some(text) = card_text_of(el.get("text")) {
        parts.push(text);
    }
    if let Some(fields) = el.get("fields").and_then(Value::as_array) {
        for field in fields {
            if let Some(text) = card_text_of(field.get("text")) {
                parts.push(text);
            }
        }
    }
}

fn collect_nested(el: &Value, parts: &mut Vec<String>) {
    for key in ["elements", "actions", "columns"] {
        if let Some(children) = el.get(key).and_then(Value::as_array) {
            for child in children {
                collect_card_element(child, parts);
            }
        }
    }
}

fn push_if_non_empty(parts: &mut Vec<String>, value: Option<&Value>) {
    if let Some(text) = non_empty_str(value) {
        parts.push(text);
    }
}
