use serde_json::{Value, json};

const MAX_POST_BYTES: usize = 28 * 1024;
const MAX_POST_CHARS: usize = 20_000;

pub fn text_to_feishu_post_if_markdown(text: &str) -> Option<Value> {
    if text.trim().is_empty() {
        return None;
    }
    let mut paragraphs: Vec<Vec<Value>> = Vec::new();
    let mut upgraded = false;
    let lines: Vec<&str> = text.split('\n').collect();
    let mut idx = 0;
    while idx < lines.len() {
        let line = lines[idx].strip_suffix('\r').unwrap_or(lines[idx]);
        if let Some((lang, end_idx)) = match_fence(&lines, idx) {
            let code = collect_fenced(&lines, idx + 1, end_idx);
            paragraphs.push(vec![json!({
                "tag": "code_block",
                "language": lang,
                "text": code,
            })]);
            upgraded = true;
            idx = end_idx + 1;
            continue;
        }
        if line.trim().is_empty() {
            idx += 1;
            continue;
        }
        let (nodes, line_upgraded) = parse_line(line);
        if !nodes.is_empty() {
            paragraphs.push(nodes);
        }
        upgraded |= line_upgraded;
        idx += 1;
    }
    if !upgraded || paragraphs.is_empty() {
        return None;
    }
    let payload = json!({
        "zh_cn": {
            "title": "",
            "content": paragraphs,
        }
    });
    let serialized = serde_json::to_string(&payload).ok()?;
    if serialized.len() > MAX_POST_BYTES || serialized.chars().count() > MAX_POST_CHARS {
        return None;
    }
    Some(payload)
}

fn match_fence(lines: &[&str], start: usize) -> Option<(String, usize)> {
    let opener = lines[start].strip_suffix('\r').unwrap_or(lines[start]);
    let trimmed = opener.trim_start_matches(' ');
    let lead = opener.len() - trimmed.len();
    if lead > 3 || !trimmed.starts_with("```") {
        return None;
    }
    let rest = trimmed.trim_start_matches('`').trim();
    let lang = normalize_lang(rest);
    let fence_len = trimmed.len() - trimmed.trim_start_matches('`').len();
    let mut idx = start + 1;
    while idx < lines.len() {
        let candidate = lines[idx].strip_suffix('\r').unwrap_or(lines[idx]);
        if is_closing_fence(candidate, fence_len) {
            return Some((lang, idx));
        }
        idx += 1;
    }
    None
}

fn is_closing_fence(line: &str, min_len: usize) -> bool {
    let trimmed = line.trim_start_matches(' ');
    let lead = line.len() - trimmed.len();
    if lead > 3 || !trimmed.starts_with("```") {
        return false;
    }
    let ticks = trimmed.bytes().take_while(|b| *b == b'`').count();
    ticks >= min_len && trimmed[ticks..].trim().is_empty()
}

fn normalize_lang(raw: &str) -> String {
    let cleaned = raw.trim().to_ascii_lowercase();
    if cleaned.is_empty() {
        return "PLAIN_TEXT".into();
    }
    let valid = cleaned
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'#' | b'_' | b'-'));
    if valid { cleaned } else { "PLAIN_TEXT".into() }
}

fn collect_fenced(lines: &[&str], start: usize, end: usize) -> String {
    lines[start..end]
        .iter()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_line(line: &str) -> (Vec<Value>, bool) {
    if let Some(heading) = strip_heading(line) {
        if heading.is_empty() {
            return (Vec::new(), false);
        }
        let (nodes, _) = parse_inline(heading, Some("bold"));
        return (nodes, true);
    }
    if let Some((prefix, body)) = normalize_bullet(line) {
        let (mut nodes, upgraded) = parse_inline(body, None);
        prepend_prefix(&mut nodes, &prefix);
        return (nodes, upgraded);
    }
    parse_inline(line, None)
}

fn strip_heading(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let after = &line[hashes..];
    after.strip_prefix(' ').map(str::trim)
}

fn normalize_bullet(line: &str) -> Option<(String, &str)> {
    let trimmed = line.trim_start_matches(' ');
    let indent = &line[..line.len() - trimmed.len()];
    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
    {
        return Some((format!("{indent}• "), rest));
    }
    None
}

fn prepend_prefix(nodes: &mut Vec<Value>, prefix: &str) {
    if let Some(first) = nodes.first_mut()
        && first.get("tag").and_then(Value::as_str) == Some("text")
        && first.get("style").is_none()
        && let Some(text) = first.get("text").and_then(Value::as_str)
    {
        first["text"] = json!(format!("{prefix}{text}"));
        return;
    }
    nodes.insert(0, json!({"tag": "text", "text": prefix}));
}

fn parse_inline(input: &str, base_style: Option<&str>) -> (Vec<Value>, bool) {
    let mut nodes: Vec<Value> = Vec::new();
    let mut buf = String::new();
    let mut upgraded = false;
    let mut pos = 0;
    while pos < input.len() {
        let rest = &input[pos..];
        if let Some((node, consumed)) = parse_at(rest) {
            flush_text(&mut nodes, &mut buf, base_style);
            nodes.push(node);
            pos += consumed;
            continue;
        }
        if let Some((node, consumed)) = parse_link(rest) {
            flush_text(&mut nodes, &mut buf, base_style);
            nodes.push(node);
            upgraded = true;
            pos += consumed;
            continue;
        }
        if let Some((node, consumed)) = parse_span(input, pos, base_style) {
            flush_text(&mut nodes, &mut buf, base_style);
            nodes.push(node);
            upgraded = true;
            pos += consumed;
            continue;
        }
        let ch = rest.chars().next().unwrap();
        buf.push(ch);
        pos += ch.len_utf8();
    }
    flush_text(&mut nodes, &mut buf, base_style);
    (nodes, upgraded)
}

fn parse_span(input: &str, pos: usize, base_style: Option<&str>) -> Option<(Value, usize)> {
    let rest = &input[pos..];
    if let Some((inner, consumed)) = parse_delimited(rest, "**") {
        return Some((styled_text(inner, "bold", base_style), consumed));
    }
    if let Some((inner, consumed)) = parse_delimited(rest, "~~") {
        return Some((styled_text(inner, "lineThrough", base_style), consumed));
    }
    if let Some((inner, consumed)) = parse_inline_code(rest) {
        let display = format!("`{inner}`");
        return Some((plain_text_node(&display, base_style), consumed));
    }
    if let Some((inner, consumed)) = parse_italic(input, pos) {
        return Some((styled_text(inner, "italic", base_style), consumed));
    }
    None
}

fn parse_at(rest: &str) -> Option<(Value, usize)> {
    let after_open = rest.strip_prefix("<at ")?;
    let id_pos = after_open.find("user_id=\"")?;
    let after_key = &after_open[id_pos + 9..];
    let id_end = after_key.find('"')?;
    let user_id = &after_key[..id_end];
    if user_id.is_empty() || user_id.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let after_id = &after_key[id_end + 1..];
    let gt = after_id.find('>')?;
    let body = &after_id[gt + 1..];
    let close = body.find("</at>")?;
    let consumed = 4 + id_pos + 9 + id_end + 1 + gt + 1 + close + 5;
    Some((json!({"tag": "at", "user_id": user_id}), consumed))
}

fn parse_link(rest: &str) -> Option<(Value, usize)> {
    let after_open = rest.strip_prefix('[')?;
    let label_end = after_open.find(']')?;
    let label = &after_open[..label_end];
    if label.is_empty() || label.contains('[') {
        return None;
    }
    let after_label = after_open[label_end + 1..].strip_prefix('(')?;
    let url_end = after_label.find(')')?;
    let url = &after_label[..url_end];
    if !is_http_url(url) {
        return None;
    }
    let consumed = 1 + label_end + 2 + url_end + 1;
    Some((json!({"tag": "a", "text": label, "href": url}), consumed))
}

fn is_http_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(host) = rest else {
        return false;
    };
    !host.is_empty() && !url.bytes().any(|b| b.is_ascii_whitespace())
}

fn parse_delimited<'a>(rest: &'a str, marker: &str) -> Option<(&'a str, usize)> {
    let after_open = rest.strip_prefix(marker)?;
    let close = after_open.find(marker)?;
    let inner = &after_open[..close];
    if inner.trim().is_empty() {
        return None;
    }
    Some((inner, marker.len() * 2 + close))
}

fn parse_inline_code(rest: &str) -> Option<(&str, usize)> {
    if rest.starts_with("```") {
        return None;
    }
    let after_open = rest.strip_prefix('`')?;
    let close = after_open.find('`')?;
    let inner = &after_open[..close];
    if inner.is_empty() {
        return None;
    }
    Some((inner, close + 2))
}

fn parse_italic(input: &str, pos: usize) -> Option<(&str, usize)> {
    let rest = &input[pos..];
    if !rest.starts_with('*') || rest.starts_with("**") {
        return None;
    }
    if input[..pos]
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    let after_open = &rest[1..];
    let first = after_open.chars().next()?;
    if first.is_whitespace() || first == '*' {
        return None;
    }
    let close = find_italic_close(after_open)?;
    let inner = &after_open[..close];
    if inner.is_empty() || inner.chars().next_back().is_some_and(char::is_whitespace) {
        return None;
    }
    if after_open[close + 1..]
        .chars()
        .next()
        .is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    Some((inner, close + 2))
}

fn find_italic_close(after_open: &str) -> Option<usize> {
    let bytes = after_open.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'*' {
            let prev_star = idx > 0 && bytes[idx - 1] == b'*';
            let next_star = idx + 1 < bytes.len() && bytes[idx + 1] == b'*';
            if !prev_star && !next_star {
                return Some(idx);
            }
        }
        idx += 1;
    }
    None
}

fn flush_text(nodes: &mut Vec<Value>, buf: &mut String, base_style: Option<&str>) {
    if buf.is_empty() {
        return;
    }
    nodes.push(plain_text_node(buf, base_style));
    buf.clear();
}

fn plain_text_node(text: &str, base_style: Option<&str>) -> Value {
    match base_style {
        Some(style) => json!({"tag": "text", "text": text, "style": [style]}),
        None => json!({"tag": "text", "text": text}),
    }
}

fn styled_text(text: &str, style: &str, base_style: Option<&str>) -> Value {
    let mut styles = Vec::new();
    if let Some(base) = base_style
        && base != style
    {
        styles.push(base);
    }
    styles.push(style);
    json!({"tag": "text", "text": text, "style": styles})
}

#[cfg(test)]
mod tests;
