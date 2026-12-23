pub fn strip_trailing_cjk_periods(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut fence = None;
    for line in input.split_inclusive(['\n']) {
        let (body, ending) = line.strip_suffix('\n').map_or((line, ""), |v| {
            if let Some(stripped) = v.strip_suffix('\r') {
                (stripped, "\r\n")
            } else {
                (v, "\n")
            }
        });
        let trimmed = body.trim_start_matches([' ', '\t']);
        let marker = if trimmed.starts_with("```") {
            Some(b'`')
        } else if trimmed.starts_with("~~~") {
            Some(b'~')
        } else {
            None
        };
        if marker.is_some() && (fence.is_none() || fence == marker) {
            fence = if fence.is_none() { marker } else { None };
            output.push_str(body);
        } else if fence.is_some() {
            output.push_str(body);
        } else {
            let whitespace = body.trim_end_matches([' ', '\t']);
            if whitespace.ends_with('。')
                && !whitespace.ends_with("。。")
                && !whitespace.ends_with(['」', '”', '』', '》', '’'])
                && !quoted_period(whitespace)
            {
                output.push_str(&whitespace[..whitespace.len() - '。'.len_utf8()]);
                output.push_str(&body[whitespace.len()..]);
            } else {
                output.push_str(body);
            }
        }
        output.push_str(ending);
    }
    output
}

pub fn sanitize_card_markdown(card: &mut serde_json::Value) {
    if let Some(object) = card.as_object_mut() {
        if object.get("text_size").and_then(serde_json::Value::as_str) == Some("notation") {
            return;
        }
        for (key, value) in object {
            if (key == "content" || key == "text") && value.is_string() {
                let text = value.as_str().unwrap_or("");
                *value = serde_json::Value::String(strip_trailing_cjk_periods(text));
            } else {
                sanitize_card_markdown(value);
            }
        }
    } else if let Some(items) = card.as_array_mut() {
        for item in items {
            sanitize_card_markdown(item);
        }
    }
}

fn quoted_period(line: &str) -> bool {
    ["「", "“", "『", "《"].iter().any(|quote| {
        line.starts_with(quote)
            && !line[quote.len()..line.len() - '。'.len_utf8()].contains('」')
            && !line[quote.len()..line.len() - '。'.len_utf8()].contains('”')
            && !line[quote.len()..line.len() - '。'.len_utf8()].contains('』')
            && !line[quote.len()..line.len() - '。'.len_utf8()].contains('》')
    })
}
