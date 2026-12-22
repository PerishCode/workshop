use super::*;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use std::fs;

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
        #[arg(long)]
        idempotency_key: Option<String>,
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
        #[arg(long, alias = "in-thread", default_value_t = false)]
        reply_in_thread: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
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
        #[arg(long)]
        idempotency_key: Option<String>,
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
fn message_body(
    markdown: &Option<String>,
    file: &Option<String>,
    title: &Option<String>,
    text: &Option<String>,
    kind: &Option<String>,
    content: &Option<String>,
) -> Result<(String, String)> {
    match markdown_body(markdown, file, title)? {
        Some(pair) => Ok(pair),
        None => body(text, kind, content),
    }
}
pub async fn execute(c: &Client, cmd: &Im) -> Result {
    match cmd {
        Im::Send {
            target,
            receive_id_type,
            receive_id,
            chat_id,
            open_id,
            text,
            msg_type,
            content,
            markdown,
            markdown_file,
            title,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let (receive_id_type, receive_id) =
                receive_target(chat_id, open_id, receive_id_type, receive_id)?;
            let (mt, ct) = message_body(markdown, markdown_file, title, text, msg_type, content)?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"send_message","receive_id_type":receive_id_type,"receive_id":receive_id,"msg_type":mt,"content":ct}})).await
        }
        Im::Reply {
            target,
            message_id,
            text,
            msg_type,
            content,
            markdown,
            markdown_file,
            title,
            reply_in_thread,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let (mt, ct) = message_body(markdown, markdown_file, title, text, msg_type, content)?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"reply_message","message_id":message_id,"msg_type":mt,"content":ct,"reply_in_thread":reply_in_thread}})).await
        }
        Im::Edit {
            target,
            message_id,
            text,
            msg_type,
            content,
            markdown,
            markdown_file,
            title,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let (mt, ct) = message_body(markdown, markdown_file, title, text, msg_type, content)?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"edit_message","message_id":message_id,"msg_type":mt,"content":ct}})).await
        }
        Im::React {
            target,
            message_id,
            emoji_type,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"add_reaction","message_id":message_id,"emoji_type":emoji_type}})).await
        }
        Im::Unreact {
            target,
            message_id,
            reaction_id,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"delete_reaction","message_id":message_id,"reaction_id":reaction_id}})).await
        }
        Im::Messages {
            target,
            container_type,
            container_id,
            page_token,
            page_size,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/im/read"),json!({"query":{"action":"list_messages","container_id_type":container_type,"container_id":container_id,"page_token":page_token,"page_size":page_size}})).await
        }
        Im::Message { target, message_id } => {
            let id = resolve_target(c, target).await?;
            c.post(
                &format!("channels/{id}/im/read"),
                json!({"query":{"action":"get_message","message_id":message_id}}),
            )
            .await
        }
        Im::Chats {
            target,
            page_token,
            page_size,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(
                &format!("channels/{id}/im/read"),
                json!({"query":{"action":"list_chats","page_token":page_token,"page_size":page_size}}),
            )
            .await
        }
        Im::Download {
            target,
            message_id,
            file_key,
            resource_type,
            out,
        } => {
            let id = resolve_target(c, target).await?;
            let v=c.post(&format!("channels/{id}/im/read"),json!({"query":{"action":"download_resource","message_id":message_id,"file_key":file_key,"resource_type":resource_type}})).await?;
            if let Some(path) = out {
                let data = v["data"]["data_base64"].as_str().ok_or("missing data")?;
                write_download(path, data)?;
            }
            Ok(v)
        }
        Im::PatchCard {
            target,
            message_id,
            card,
            card_file,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let raw = card
                .clone()
                .or_else(|| card_file.as_ref().and_then(|p| fs::read_to_string(p).ok()))
                .ok_or("--card or --card-file required")?;
            let value: Value = serde_json::from_str(&raw)?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"patch_card","message_id":message_id,"card":value}})).await
        }
        Im::Upload {
            target,
            kind,
            file,
            content_type,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let data = B64.encode(fs::read(file)?);
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"upload_media","kind":kind,"file_name":file,"content_type":content_type.clone().unwrap_or_else(||"application/octet-stream".into()),"data_base64":data}})).await
        }
        Im::Intent {
            target,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            c.get(&format!("channels/{id}/intents/{idempotency_key}"))
                .await
        }
        Im::Reconcile {
            target,
            intent_id,
            action,
            external_id,
            code,
            reason,
        } => {
            let id = resolve_target(c, target).await?;
            let resolution = reconcile_body(action, external_id, code, reason)?;
            c.post(
                &format!("channels/{id}/intents/{intent_id}/reconcile"),
                json!({"resolution":resolution}),
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_builds_card_without_text_fallback() {
        let (kind, raw) = message_body(
            &Some("**Hello**".into()),
            &None,
            &Some("Update".into()),
            &None,
            &None,
            &None,
        )
        .unwrap();
        assert_eq!(kind, "interactive");
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["schema"], "2.0");
        assert_eq!(parsed["header"]["title"]["content"], "Update");
        assert!(parsed["body"].get("header").is_none());
        assert_eq!(parsed["body"]["elements"][0]["content"], "**Hello**");
    }

    #[test]
    fn markdown_omits_blank_title() {
        let (_, raw) = message_body(
            &Some("text".into()),
            &None,
            &Some("  ".into()),
            &None,
            &None,
            &None,
        )
        .unwrap();
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert!(parsed.get("header").is_none());
        assert!(parsed["body"].get("header").is_none());
    }
}
