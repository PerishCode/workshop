use super::text_to_feishu_post_if_markdown;
use crate::card::flatten_message;
use serde_json::{Value, json};

#[test]
fn plain_text_returns_none() {
    assert_eq!(text_to_feishu_post_if_markdown(""), None);
    assert_eq!(text_to_feishu_post_if_markdown("   \n\t  "), None);
    assert_eq!(text_to_feishu_post_if_markdown("收到，马上处理"), None);
    assert_eq!(text_to_feishu_post_if_markdown("hello world"), None);
    assert_eq!(text_to_feishu_post_if_markdown("2 * 3 * 4"), None);
    assert_eq!(text_to_feishu_post_if_markdown("a*b*c"), None);
}

#[test]
fn rich_markdown_builds_valid_post() {
    let input = [
        "# Status",
        "Check **bold**, *italic*, ~~old~~, `cargo test`, [docs](https://example.com) and <at user_id=\"ou_1\">Alice</at>",
        "- first **item**",
        "```rust",
        "fn main() {}",
        "```",
    ]
    .join("\n");
    let post = text_to_feishu_post_if_markdown(&input).expect("should upgrade");
    let content = post
        .pointer("/zh_cn/content")
        .and_then(Value::as_array)
        .expect("content array");
    assert_eq!(
        post.pointer("/zh_cn/title").and_then(Value::as_str),
        Some("")
    );
    assert_eq!(content.len(), 4);
    assert_eq!(
        content[0][0],
        json!({"tag": "text", "text": "Status", "style": ["bold"]})
    );
    let line = content[1].as_array().expect("paragraph array");
    assert!(
        line.iter()
            .any(|n| n == &json!({"tag": "text", "text": "bold", "style": ["bold"]}))
    );
    assert!(
        line.iter()
            .any(|n| n == &json!({"tag": "text", "text": "italic", "style": ["italic"]}))
    );
    assert!(
        line.iter()
            .any(|n| n == &json!({"tag": "text", "text": "old", "style": ["lineThrough"]}))
    );
    assert!(line.iter().any(
        |n| n["tag"] == "text" && n["text"].as_str().is_some_and(|s| s.contains("cargo test"))
    ));
    assert!(line.iter().all(|n| n["tag"] != "md"));
    assert!(
        line.iter()
            .any(|n| n == &json!({"tag": "a", "text": "docs", "href": "https://example.com"}))
    );
    assert!(
        line.iter()
            .any(|n| n == &json!({"tag": "at", "user_id": "ou_1"}))
    );
    assert_eq!(content[2][0], json!({"tag": "text", "text": "• first "}));
    assert_eq!(
        content[2][1],
        json!({"tag": "text", "text": "item", "style": ["bold"]})
    );
    assert_eq!(
        content[3][0],
        json!({"tag": "code_block", "language": "rust", "text": "fn main() {}"})
    );
}

#[test]
fn malformed_markers_preserved_literally() {
    assert_eq!(text_to_feishu_post_if_markdown("**unclosed"), None);
    assert_eq!(text_to_feishu_post_if_markdown("[broken](not-a-url)"), None);
    assert_eq!(text_to_feishu_post_if_markdown("2 * 3 * 4"), None);
    let mixed = "**ok** and **unclosed and [broken](not-a-url) and 2 * 3 * 4";
    let post = text_to_feishu_post_if_markdown(mixed).expect("upgrades valid bold");
    let flat = flatten_message("post", &post.to_string());
    assert!(flat.contains("ok"));
    assert!(flat.contains("**unclosed"));
    assert!(flat.contains("[broken](not-a-url)"));
    assert!(flat.contains("2 * 3 * 4"));
}

#[test]
fn oversized_payload_returns_none() {
    let huge = format!("**{}**", "a".repeat(30 * 1024));
    assert_eq!(text_to_feishu_post_if_markdown(&huge), None);
}

#[test]
fn unclosed_fence_does_not_drop_text() {
    let input = "```rust\nlet x = 1;";
    assert_eq!(text_to_feishu_post_if_markdown(input), None);
    let mixed = "# Title\n```rust\nlet x = 1;";
    let post = text_to_feishu_post_if_markdown(mixed).expect("heading triggers post");
    let flat = flatten_message("post", &post.to_string());
    assert!(flat.contains("Title"));
    assert!(flat.contains("let x = 1;"));
}

#[test]
fn flatten_round_trips_post_nodes() {
    let para = json!([
        {"tag": "text", "text": "Hi "},
        {"tag": "at", "user_id": "ou_1"},
        {"tag": "text", "text": " see "},
        {"tag": "a", "text": "link", "href": "https://example.com"}
    ]);
    let post = json!({
        "zh_cn": {
            "title": "Report",
            "content": [
                para,
                [{"tag": "code_block", "language": "rust", "text": "fn run() {}"}],
                [{"tag": "md", "text": "**summary**"}]
            ]
        }
    });
    let flat = flatten_message("post", &post.to_string());
    assert!(flat.contains("# Report"));
    assert!(flat.contains("@ou_1"));
    assert!(flat.contains("[link](https://example.com)"));
    assert!(flat.contains("```rust\nfn run() {}\n```"));
    assert!(flat.contains("**summary**"));
}

#[test]
fn heading_preserves_link_and_at_and_empty_lines() {
    let input = "## See [here](https://example.com) <at user_id=\"ou_9\">Bob</at>\n\n**done**";
    let post = text_to_feishu_post_if_markdown(input).expect("should upgrade");
    let content = post
        .pointer("/zh_cn/content")
        .and_then(Value::as_array)
        .expect("content");
    assert_eq!(content.len(), 2);
    assert!(content.iter().all(|p| !p.as_array().unwrap().is_empty()));
    let head = content[0].as_array().unwrap();
    assert!(head.iter().any(|n| n["tag"] == "a"));
    assert!(
        head.iter()
            .any(|n| n["tag"] == "at" && n["user_id"] == "ou_9")
    );
}
