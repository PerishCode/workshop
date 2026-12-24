use super::*;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use std::fs;

mod feishu;
mod media;
mod read;
mod recall;
mod send;
mod status;

pub use feishu::{FeishuIm, execute as execute_feishu};

#[derive(Subcommand)]
pub enum Im {
    Send {
        #[command(flatten)]
        target: Target,
        #[arg(long, conflicts_with_all = ["chat_id", "open_id"])]
        receive_id_type: Option<String>,
        #[arg(long, conflicts_with_all = ["chat_id", "open_id"])]
        receive_id: Option<String>,
        #[arg(long, conflicts_with_all = ["receive_id_type", "receive_id", "open_id"])]
        chat_id: Option<String>,
        #[arg(long, conflicts_with_all = ["receive_id_type", "receive_id", "chat_id"])]
        open_id: Option<String>,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        msg_type: Option<String>,
        #[arg(long)]
        content: Option<String>,
        #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown_file"])]
        markdown: Option<String>,
        #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown"])]
        markdown_file: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, value_parser = ["digest", "decision", "diagnosis", "status"])]
        card_template: Option<String>,
        #[arg(long)]
        template_data: Option<String>,
        #[arg(long)]
        template_data_file: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        overwrite_ingress: Option<String>,
        #[arg(long)]
        footer: Option<String>,
        #[arg(long)]
        raw_text: bool,
        #[arg(long)]
        preserve_periods: Option<bool>,
    },
    Reply {
        #[command(flatten)]
        target: Target,
        #[arg(long, alias = "reply-to")]
        message_id: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        msg_type: Option<String>,
        #[arg(long)]
        content: Option<String>,
        #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown_file"])]
        markdown: Option<String>,
        #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown"])]
        markdown_file: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, value_parser = ["digest", "decision", "diagnosis", "status"])]
        card_template: Option<String>,
        #[arg(long)]
        template_data: Option<String>,
        #[arg(long)]
        template_data_file: Option<String>,
        #[arg(long, alias = "in-thread", default_value_t = false)]
        reply_in_thread: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long)]
        overwrite_ingress: Option<String>,
        #[arg(long)]
        footer: Option<String>,
        #[arg(long)]
        raw_text: bool,
        #[arg(long)]
        preserve_periods: Option<bool>,
    },
    Edit {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        msg_type: Option<String>,
        #[arg(long)]
        content: Option<String>,
        #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown_file"])]
        markdown: Option<String>,
        #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown"])]
        markdown_file: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    React {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        emoji_type: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Unreact {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        reaction_id: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Recall {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        fallback_archive: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Messages {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        container_type: String,
        #[arg(long)]
        container_id: String,
        #[arg(long)]
        page_token: Option<String>,
        #[arg(long)]
        page_size: Option<u32>,
    },
    Message {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
    },
    Chats {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        page_token: Option<String>,
        #[arg(long)]
        page_size: Option<u32>,
    },
    Download {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        file_key: String,
        #[arg(long)]
        resource_type: String,
        #[arg(long)]
        out: Option<String>,
    },
    PatchCard {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        card: Option<String>,
        #[arg(long)]
        card_file: Option<String>,
        #[arg(long, value_parser = ["digest", "decision", "diagnosis", "status"])]
        card_template: Option<String>,
        #[arg(long)]
        template_data: Option<String>,
        #[arg(long)]
        template_data_file: Option<String>,
        #[arg(long)]
        footer: Option<String>,
        #[arg(long)]
        preserve_periods: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Status {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        ingress: String,
        #[arg(long)]
        stage: String,
        #[arg(long)]
        detail: Option<String>,
    },
    Progress {
        #[arg(long, alias = "id", value_name = "NAME|UUID")]
        channel: Option<String>,
        #[arg(long)]
        ingress: String,
        #[arg(long)]
        label: String,
        #[arg(long)]
        eta: Option<String>,
    },
    Upload {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        kind: String,
        #[arg(long)]
        file: String,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Intent {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        idempotency_key: String,
    },
    Reconcile {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        intent_id: String,
        #[arg(long)]
        action: String,
        #[arg(long)]
        external_id: Option<String>,
        #[arg(long)]
        code: Option<String>,
        #[arg(long)]
        reason: Option<String>,
    },
}
fn reconcile_body(
    action: &str,
    external_id: &Option<String>,
    code: &Option<String>,
    reason: &Option<String>,
) -> Result<Value> {
    match action {
        "applied" => Ok(
            json!({"action":"mark_applied","external_message_id":external_id.clone().ok_or("--external-id required")?}),
        ),
        "failed" => Ok(
            json!({"action":"mark_failed_terminal","code":code.clone().ok_or("--code required")?,"reason":reason.clone().ok_or("--reason required")?}),
        ),
        "cancel" => Ok(json!({"action":"cancel"})),
        _ => Err("--action must be applied, failed, or cancel".into()),
    }
}
fn write_download(path: &str, data: &str) -> Result<()> {
    fs::write(
        path,
        base64::engine::general_purpose::STANDARD.decode(data)?,
    )?;
    Ok(())
}
fn key(k: &Option<String>) -> String {
    k.clone()
        .unwrap_or_else(|| format!("cli-{}", Uuid::now_v7()))
}
fn receive_target<'a>(
    chat: &'a Option<String>,
    open: &'a Option<String>,
    kind: &'a Option<String>,
    id: &'a Option<String>,
) -> Result<(&'a str, &'a str)> {
    match (chat, open, kind, id) {
        (Some(v), None, None, None) => Ok(("chat_id", v)),
        (None, Some(v), None, None) => Ok(("open_id", v)),
        (None, None, Some(t), Some(v)) => Ok((t, v)),
        _ => Err("provide receive-id-type/receive-id or chat-id/open-id".into()),
    }
}
fn body(
    text: &Option<String>,
    msg_type: &Option<String>,
    content: &Option<String>,
) -> Result<(String, String)> {
    if let Some(t) = text {
        return Ok(("text".into(), json!({"text":t}).to_string()));
    }
    Ok((
        msg_type.clone().ok_or("--msg-type required")?,
        content.clone().ok_or("--content required")?,
    ))
}
fn markdown_body(
    markdown: &Option<String>,
    file: &Option<String>,
    title: &Option<String>,
) -> Result<Option<(String, String)>> {
    let raw = if let Some(value) = markdown.clone() {
        value
    } else if let Some(path) = file {
        if path == "-" {
            use std::io::Read;
            let mut value = String::new();
            std::io::stdin().read_to_string(&mut value)?;
            value
        } else {
            fs::read_to_string(path)?
        }
    } else {
        return Ok(None);
    };
    let mut card = json!({"schema":"2.0","config":{"wide_screen_mode":true},"body":{"elements":[{"tag":"markdown","content":raw}]}});
    if let Some(title) = title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        card["header"] = json!({"title":{"tag":"plain_text","content":title}});
    }
    Ok(Some(("interactive".into(), card.to_string())))
}
fn template_body(
    kind: &Option<String>,
    data: &Option<String>,
    file: &Option<String>,
) -> Result<Option<(String, String)>> {
    let Some(kind) = kind else { return Ok(None) };
    let raw = data
        .clone()
        .or_else(|| file.as_ref().and_then(|path| fs::read_to_string(path).ok()))
        .ok_or("--template-data or --template-data-file required")?;
    let value: Value = serde_json::from_str(&raw)?;
    Ok(Some((
        "interactive".into(),
        workshop_channel::render_card_template(kind, &value)?.to_string(),
    )))
}
fn message_body(
    markdown: &Option<String>,
    file: &Option<String>,
    title: &Option<String>,
    text: &Option<String>,
    kind: &Option<String>,
    content: &Option<String>,
    template: &Option<String>,
    template_data: &Option<String>,
    template_file: &Option<String>,
) -> Result<(String, String)> {
    if let Some(pair) = template_body(template, template_data, template_file)? {
        return Ok(pair);
    }
    match markdown_body(markdown, file, title)? {
        Some(pair) => Ok(pair),
        None => body(text, kind, content),
    }
}
pub use send::execute;
