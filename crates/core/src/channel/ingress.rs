use super::*;

pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn compute_anchor_key(
    chat_type: &str,
    chat_id: &str,
    root_id: Option<&str>,
    external_id: &str,
) -> String {
    if chat_type == "p2p" {
        format!("p2p:{chat_id}")
    } else {
        format!("thread:{chat_id}/{}", root_id.unwrap_or(external_id))
    }
}

pub fn normalize_mentions(text: &str, mentions: &[IngressMention]) -> String {
    mentions.iter().fold(text.to_string(), |v, m| {
        v.replace(&m.key, &format!("@{}", m.name))
    })
}

pub fn format_board_body(event: &IngressEvent) -> String {
    let sender = event.sender_name.as_deref().unwrap_or(&event.sender_id);
    let body = normalize_mentions(&event.text, &event.mentions);
    format!(
        "<workshop-channel event=\"ingress\" channel_id=\"{}\" ingress_id=\"{}\" anchor=\"{}\" external_id=\"{}\" chat_id=\"{}\" root_id=\"{}\" sender=\"{}\" reply_rights=\"none\">{}</workshop-channel>",
        event.channel_id,
        event.id,
        escape_xml(&event.anchor_key),
        escape_xml(&event.external_id),
        escape_xml(&event.chat_id),
        escape_xml(event.root_id.as_deref().unwrap_or("")),
        escape_xml(sender),
        escape_xml(&body)
    )
}

pub fn format_board_body_with_context(
    event: &IngressEvent,
    context: &[(String, String, String)],
    limit: usize,
) -> String {
    let base = format_board_body(event);
    let items = context
        .iter()
        .filter(|(id, _, _)| id != &event.external_id)
        .take(limit.min(15))
        .map(|(_, sender, text)| {
            format!(
                "<item sender=\"{}\">{}</item>",
                escape_xml(sender),
                escape_xml(text)
            )
        })
        .collect::<Vec<_>>();
    if items.is_empty() {
        return base;
    }
    format!(
        "{}<context count=\"{}\">{}</context>",
        base,
        items.len(),
        items.join("")
    )
}

pub fn format_board_body_named(channel_name: &str, event: &IngressEvent) -> String {
    let sender = event.sender_name.as_deref().unwrap_or(&event.sender_id);
    let body = normalize_mentions(&event.text, &event.mentions);
    format!(
        "<workshop-channel event=\"ingress\" channel_id=\"{}\" channel_name=\"{}\" ingress_id=\"{}\" anchor=\"{}\" external_id=\"{}\" chat_id=\"{}\" root_id=\"{}\" sender=\"{}\" reply_rights=\"none\">{}</workshop-channel>",
        event.channel_id,
        escape_xml(channel_name),
        event.id,
        escape_xml(&event.anchor_key),
        escape_xml(&event.external_id),
        escape_xml(&event.chat_id),
        escape_xml(event.root_id.as_deref().unwrap_or("")),
        escape_xml(sender),
        escape_xml(&body)
    )
}
