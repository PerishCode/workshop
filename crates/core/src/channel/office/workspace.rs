use serde_json::{Value, json};

pub fn validate_office_segment(value: &str, label: &str) -> Result<(), String> {
    let bad = |c: char| {
        matches!(c, '/' | '\\' | '?' | '#' | '%' | '@') || c.is_whitespace() || c.is_control()
    };
    if value.is_empty() || value.len() > 256 || value.contains("..") || value.chars().any(bad) {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

pub fn validate_office_range(value: &str, label: &str) -> Result<(), String> {
    let bad = |c: char| matches!(c, '/' | '\\' | '?' | '#' | '%' | '@') || c.is_control();
    if value.trim().is_empty()
        || value.len() > 256
        || value.contains("..")
        || value.chars().any(bad)
    {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

pub fn validate_office_file_name(value: &str, label: &str) -> Result<(), String> {
    let bad = |c: char| matches!(c, '/' | '\\' | '"') || c.is_control();
    if value.trim().is_empty()
        || value.len() > 255
        || value.contains("..")
        || value.chars().any(bad)
    {
        return Err(format!("invalid {label}"));
    }
    Ok(())
}

pub fn redact_channel_text(raw: &str, secrets: &[&str]) -> String {
    let mut text = raw.trim().to_string();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(secret, "[redacted]");
    }
    let low = text.to_ascii_lowercase();
    if low.contains("authorization") || low.contains("bearer ") || low.contains("app_secret") {
        text = "redacted upstream error".into();
    }
    if text.chars().count() > 240 {
        format!("{}…", text.chars().take(240).collect::<String>())
    } else {
        text
    }
}

pub fn extract_wiki_target(data: &Value) -> Option<(String, String)> {
    let node = data.get("node").unwrap_or(data);
    let obj_type = node.get("obj_type")?.as_str()?.trim();
    let obj_token = node.get("obj_token")?.as_str()?.trim();
    if obj_type.is_empty() || obj_token.is_empty() {
        return None;
    }
    Some((obj_type.to_string(), obj_token.to_string()))
}

fn text_block(block_type: u32, key: &str, content: &str) -> Value {
    let run = json!({ "text_run": { "content": content } });
    json!({ "block_type": block_type, key: { "elements": [run] } })
}

fn code_language(lang: &str) -> u32 {
    match lang.trim().to_ascii_lowercase().as_str() {
        "bash" | "sh" | "shell" | "zsh" => 7,
        "json" => 28,
        "python" | "py" => 49,
        "rust" | "rs" => 53,
        "sql" => 56,
        "typescript" | "ts" => 63,
        "javascript" | "js" => 30,
        "yaml" | "yml" => 67,
        "markdown" | "md" => 39,
        _ => 1,
    }
}

fn parse_heading(line: &str) -> Option<(u32, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = line[hashes..].strip_prefix(' ')?;
    Some((hashes as u32, rest.trim()))
}

fn parse_ordered(line: &str) -> Option<&str> {
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let rest = line[digits..].strip_prefix(". ")?;
    Some(rest.trim())
}

pub fn markdown_to_docx_blocks(markdown: &str) -> Vec<Value> {
    let mut blocks = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines = Vec::new();
    for raw in markdown.lines() {
        let trimmed = raw.trim_end();
        if let Some(fence) = trimmed.trim_start().strip_prefix("```") {
            if in_code {
                let mut block = text_block(14, "code", &code_lines.join("\n"));
                block["code"]["style"] = json!({"language": code_language(&code_lang)});
                blocks.push(block);
                code_lines.clear();
                code_lang.clear();
                in_code = false;
            } else {
                in_code = true;
                code_lang = fence.trim().to_string();
            }
            continue;
        }
        if in_code {
            code_lines.push(trimmed.to_string());
            continue;
        }
        let line = trimmed.trim();
        if line.is_empty() {
            continue;
        }
        blocks.push(convert_line(line));
    }
    if in_code {
        let mut block = text_block(14, "code", &code_lines.join("\n"));
        block["code"]["style"] = json!({"language": code_language(&code_lang)});
        blocks.push(block);
    }
    blocks
}

fn convert_line(line: &str) -> Value {
    if let Some((level, content)) = parse_heading(line) {
        let key = format!("heading{level}");
        return text_block(2 + level, &key, content);
    }
    if let Some(content) = line.strip_prefix("> ") {
        return text_block(15, "quote", content.trim());
    }
    if let Some(content) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return text_block(12, "bullet", content.trim());
    }
    if let Some(content) = parse_ordered(line) {
        return text_block(13, "ordered", content);
    }
    text_block(2, "text", line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_converts_common_block_types() {
        let md = [
            "# Heading One",
            "## Heading Two",
            "Plain paragraph",
            "- Bullet item",
            "* Star item",
            "1. First ordered",
            "> Quoted line",
            "```rust",
            "fn main() {}",
            "```",
        ]
        .join("\n");
        let blocks = markdown_to_docx_blocks(&md);
        assert_eq!(blocks.len(), 8);
        assert_eq!(blocks[0]["block_type"], 3);
        assert_eq!(
            blocks[0]["heading1"]["elements"][0]["text_run"]["content"],
            "Heading One"
        );
        assert_eq!(blocks[1]["block_type"], 4);
        assert_eq!(blocks[2]["block_type"], 2);
        assert_eq!(blocks[3]["block_type"], 12);
        assert_eq!(blocks[4]["block_type"], 12);
        assert_eq!(blocks[5]["block_type"], 13);
        assert_eq!(blocks[6]["block_type"], 15);
        assert_eq!(blocks[7]["block_type"], 14);
        assert_eq!(blocks[7]["code"]["style"]["language"], 53);
    }

    #[test]
    fn markdown_closes_unterminated_code_fence() {
        let blocks = markdown_to_docx_blocks("```json\n{\"ok\":true}");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["block_type"], 14);
        assert_eq!(blocks[0]["code"]["style"]["language"], 28);
    }

    #[test]
    fn wiki_target_extracts_nested_and_flat_nodes() {
        let nested = json!({"node": {"obj_type": "docx", "obj_token": "doc_123"}});
        assert_eq!(
            extract_wiki_target(&nested),
            Some(("docx".into(), "doc_123".into()))
        );
        let flat = json!({"obj_type": "sheet", "obj_token": "sht_123"});
        assert_eq!(
            extract_wiki_target(&flat),
            Some(("sheet".into(), "sht_123".into()))
        );
        assert_eq!(
            extract_wiki_target(&json!({"node": {"obj_type": ""}})),
            None
        );
    }

    #[test]
    fn office_range_accepts_sheet_notation_and_rejects_traversal() {
        assert!(validate_office_range("Sheet1!A1:C5", "range").is_ok());
        assert!(validate_office_range("Summary Sheet!A1:B2", "range").is_ok());
        assert!(validate_office_range("../bad", "range").is_err());
        assert!(validate_office_range("A1/B2", "range").is_err());
        assert!(validate_office_range("A1?x=1", "range").is_err());
        assert!(validate_office_range(" ", "range").is_err());
    }
}
