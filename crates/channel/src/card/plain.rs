use serde_json::{Value, json};

pub fn preview_summary(text: &str, max_chars: usize) -> String {
    let line = text
        .lines()
        .find(|value| !value.trim().is_empty())
        .unwrap_or("");
    let clean = line.replace("**", "").replace('`', "");
    let clean = clean.trim_start_matches('#').trim_start();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars = clean.chars().collect::<Vec<_>>();
    if chars.len() <= max_chars {
        clean
    } else {
        chars
            .into_iter()
            .take(max_chars.saturating_sub(1))
            .chain(['…'])
            .collect()
    }
}

pub fn notation_footer(text: &str) -> Value {
    let raw = text.chars().take(64).collect::<String>();
    let escaped = raw
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    json!({"tag":"markdown","text_size":"notation","content":format!("<font color='grey'>{escaped}</font>")})
}

pub fn build_auto_footer(
    agent_name: Option<&str>,
    model: Option<&str>,
    elapsed_secs: Option<u64>,
) -> Option<String> {
    let model = model.map(|value| {
        value
            .trim()
            .split('/')
            .next_back()
            .unwrap_or(value)
            .chars()
            .take(18)
            .collect::<String>()
    });
    let mut parts = Vec::new();
    for value in [
        agent_name.map(str::trim).map(String::from),
        model,
        elapsed_secs.map(|value| format!("{value}s")),
    ] {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            parts.push(value);
        }
    }
    let value = parts.join(" · ");
    (!value.is_empty()).then(|| value.chars().take(64).collect())
}

pub fn append_card_footer(card: &mut Value, footer: &str) {
    let Some(elements) = card
        .pointer_mut("/body/elements")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    if elements
        .last()
        .and_then(|value| value.get("text_size"))
        .and_then(Value::as_str)
        == Some("notation")
    {
        return;
    }
    elements.push(notation_footer(footer));
}

pub fn plain_with_footer(body: &str, footer: Option<&str>) -> Value {
    let mut elements = vec![json!({"tag":"markdown","content":body})];
    if let Some(value) = footer.map(str::trim).filter(|value| !value.is_empty()) {
        elements.push(notation_footer(value));
    }
    json!({"schema":"2.0","config":{"update_multi":true,"width_mode":"default","summary":{"content":preview_summary(body, 60)}},"body":{"padding":"12px 14px","vertical_spacing":"8px","elements":elements}})
}
