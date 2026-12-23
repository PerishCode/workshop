pub mod intake;
use super::*;
use std::fs;

#[derive(Args)]
pub struct Drafttarget {
    #[arg(value_name = "CHANNEL")]
    pub channel: Option<String>,
    #[arg(long)]
    pub chat_id: Option<String>,
    #[arg(long)]
    pub open_id: Option<String>,
    #[arg(long)]
    pub reply_to: Option<String>,
    #[arg(long)]
    pub in_thread: bool,
}
#[derive(Subcommand)]
pub enum Draft {
    Create {
        #[command(flatten)]
        target: Drafttarget,
        #[arg(long)]
        markdown: Option<String>,
        #[arg(long)]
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
        overwrite_ingress: Option<String>,
        #[arg(long)]
        dedupe_key: Option<String>,
        #[arg(long)]
        source_ingress: Option<String>,
        #[arg(long)]
        from_material: Option<String>,
        #[arg(long)]
        footer: Option<String>,
        #[arg(long)]
        raw_text: bool,
        #[arg(long)]
        preserve_periods: Option<bool>,
    },
    List {
        channel: Option<String>,
        #[arg(long)]
        status: Option<String>,
        #[arg(long, default_value_t = 100)]
        limit: u32,
    },
    Show {
        channel: String,
        draft_id: String,
    },
    Publish {
        channel: String,
        draft_id: String,
    },
    Discard {
        channel: String,
        draft_id: String,
        #[arg(long)]
        reason: Option<String>,
    },
}
fn default_channel(data: &Value) -> Result<String> {
    let rows = data["channels"].as_array().ok_or("missing channels")?;
    let selected = std::env::var("WORKSHOP_DEFAULT_CHANNEL").ok();
    let candidates: Vec<&Value> = rows.iter().filter(|row| active_feishu(row)).collect();
    if let Some(value) = selected {
        let matches: Vec<&Value> = candidates
            .into_iter()
            .filter(|row| channel_matches(row, &value))
            .collect();
        return unique_channel(matches, "WORKSHOP_DEFAULT_CHANNEL");
    }
    unique_channel(candidates, "channel_id")
}
fn channel_matches(row: &&Value, value: &str) -> bool {
    row["id"].as_str() == Some(value) || row["name"].as_str() == Some(value)
}
fn unique_channel(rows: Vec<&Value>, hint: &str) -> Result<String> {
    match rows.as_slice() {
        [row] => row["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "channel has no id".into()),
        [] => Err(format!("no unique active delivery channel found, specify {hint}").into()),
        _ => Err(format!("multiple active delivery channels found, specify {hint}").into()),
    }
}
fn active_feishu(row: &&Value) -> bool {
    row["kind"] == "feishu" && row["mode"] == "ingress_and_delivery" && row["retired_at"].is_null()
}
async fn resolve_channel(c: &Client, value: Option<&str>) -> Result<String> {
    match value {
        Some(value) => resolve(c, value).await.map(|id| id.to_string()),
        None => default_channel(&c.get("channels").await?),
    }
}
fn markdown(value: Option<String>, file: Option<String>) -> Result<String> {
    match (value, file) {
        (Some(value), None) => Ok(value),
        (None, Some(path)) if path == "-" => {
            let mut value = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut value)?;
            Ok(value)
        }
        (None, Some(path)) => Ok(fs::read_to_string(path)?),
        _ => Err("pass exactly one of --markdown or --markdown-file".into()),
    }
}
fn parse_template_data(value: &Option<String>, file: &Option<String>) -> Result<Option<Value>> {
    let raw = value
        .clone()
        .or_else(|| file.as_ref().and_then(|path| fs::read_to_string(path).ok()));
    raw.map(|raw| serde_json::from_str::<Value>(&raw))
        .transpose()
        .map_err(Into::into)
}
fn target_value(target: &Drafttarget) -> Result<Value> {
    if let Some(message_id) = &target.reply_to {
        return Ok(
            json!({"type":"reply_message","message_id":message_id,"reply_in_thread":target.in_thread}),
        );
    }
    let (kind, value) = target
        .chat_id
        .as_ref()
        .map(|v| ("chat_id", v))
        .or_else(|| target.open_id.as_ref().map(|v| ("open_id", v)))
        .ok_or("pass --chat-id, --open-id, or --reply-to")?;
    Ok(json!({"type":"send_message","receive_id_type":kind,"receive_id":value}))
}
fn draft_path(id: &str, status: Option<&str>, limit: u32) -> String {
    format!(
        "channels/{id}/drafts?limit={limit}{}",
        status.map(|v| format!("&status={v}")).unwrap_or_default()
    )
}
fn delivery_error(value: &Value) -> String {
    value["intent"]["outcome"]["reason"]
        .as_str()
        .or_else(|| value["intent"]["outcome"]["code"].as_str())
        .unwrap_or("delivery did not succeed")
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivery_error_preserves_provider_reason() {
        let value = json!({
            "intent": {"outcome": {"state": "failed_terminal", "code": "200621", "reason": "invalid card"}}
        });
        assert_eq!(delivery_error(&value), "invalid card");
    }

    #[test]
    fn delivery_error_falls_back_to_provider_code() {
        let value = json!({
            "intent": {"outcome": {"state": "failed_terminal", "code": "200621"}}
        });
        assert_eq!(delivery_error(&value), "200621");
    }
}
pub async fn execute(c: &Client, cmd: &Draft) -> Result {
    match cmd {
        Draft::Create {
            target,
            markdown: body,
            markdown_file,
            title,
            card_template,
            template_data,
            template_data_file,
            overwrite_ingress,
            dedupe_key,
            source_ingress,
            footer,
            raw_text,
            preserve_periods,
            ..
        } => {
            let id = resolve_channel(c, target.channel.as_deref()).await?;
            let target = target_value(target)?;
            let data = parse_template_data(template_data, template_data_file)?;
            let markdown_value = if card_template.is_some() {
                None
            } else {
                Some(markdown(body.clone(), markdown_file.clone())?)
            };
            c.post(&format!("channels/{id}/drafts"), json!({"target":target,"markdown":markdown_value,"title":title,"card_template":card_template,"template_data":data,"overwrite_ingress":overwrite_ingress,"dedupe_key":dedupe_key,"source_ingress_id":source_ingress,"footer":footer,"raw_text":raw_text,"preserve_periods":preserve_periods})).await
        }
        Draft::List {
            channel,
            status,
            limit,
        } => {
            let id = resolve_channel(c, channel.as_deref()).await?;
            c.get(&draft_path(&id, status.as_deref(), *limit)).await
        }
        Draft::Show { channel, draft_id } => {
            let id = resolve_channel(c, Some(channel)).await?;
            c.get(&format!("channels/{id}/drafts/{draft_id}")).await
        }
        Draft::Publish { channel, draft_id } => {
            let id = resolve_channel(c, Some(channel)).await?;
            let path = format!("channels/{id}/drafts/{draft_id}/publish");
            let result = c.post(&path, json!({})).await?;
            if result["intent"]["outcome"]["state"] != "applied" {
                return Err(delivery_error(&result).into());
            }
            Ok(result)
        }
        Draft::Discard {
            channel,
            draft_id,
            reason,
        } => {
            let id = resolve_channel(c, Some(channel)).await?;
            c.post(
                &format!("channels/{id}/drafts/{draft_id}/discard"),
                json!({"reason":reason}),
            )
            .await
        }
    }
}
