use super::super::*;
use serde_json::Map;

#[derive(Subcommand)]
pub enum Intake {
    Create {
        channel: String,
        #[arg(long)]
        to_chat: String,
        #[arg(long)]
        target_open_id: String,
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long, allow_hyphen_values = true)]
        summary: Option<String>,
        #[arg(long = "field", required = true)]
        fields: Vec<String>,
        #[arg(long = "ttl", default_value_t = 900)]
        ttl_secs: u64,
        #[arg(long)]
        source_ingress: Option<String>,
        #[arg(long)]
        overwrite_ingress: Option<String>,
        #[arg(long)]
        notify_agent: Option<String>,
        #[arg(long)]
        consumer_group: Option<String>,
    },
    Show {
        id: String,
    },
    Cancel {
        id: String,
        #[arg(long)]
        channel: Option<String>,
    },
}

fn build_create_body(
    to_chat: &str,
    target_open_id: &str,
    title: &str,
    summary: Option<&str>,
    fields: &[String],
    ttl_secs: u64,
    source_ingress: Option<&str>,
    overwrite_ingress: Option<&str>,
    notify_agent: Option<&str>,
    consumer_group: Option<&str>,
) -> Value {
    let mut body = Map::new();
    body.insert("chat_id".into(), json!(to_chat));
    body.insert("target_open_id".into(), json!(target_open_id));
    body.insert("title".into(), json!(title));
    body.insert("field_specs".into(), json!(fields));
    body.insert("ttl_secs".into(), json!(ttl_secs));
    body.insert("on_timeout".into(), json!("expire"));
    if let Some(value) = summary {
        body.insert("summary".into(), json!(value));
    }
    if let Some(value) = source_ingress {
        body.insert("source_ingress_id".into(), json!(value));
    }
    if let Some(value) = overwrite_ingress {
        body.insert("overwrite_ingress_id".into(), json!(value));
    }
    if let Some(value) = notify_agent {
        body.insert("notify_agent".into(), json!(value));
    }
    if let Some(value) = consumer_group {
        body.insert("consumer_group_id".into(), json!(value));
    }
    Value::Object(body)
}

async fn cancel_path(c: &Client, channel: &str, id: &str) -> Result<String> {
    Ok(format!(
        "channels/{}/intakes/{id}/cancel",
        super::super::resolve(c, channel).await?
    ))
}

pub async fn execute(c: &Client, cmd: &Intake) -> Result {
    match cmd {
        Intake::Create {
            channel,
            to_chat,
            target_open_id,
            title,
            summary,
            fields,
            ttl_secs,
            source_ingress,
            overwrite_ingress,
            notify_agent,
            consumer_group,
        } => {
            let id = super::super::resolve(c, channel).await?;
            let body = build_create_body(
                to_chat,
                target_open_id,
                title,
                summary.as_deref(),
                fields,
                *ttl_secs,
                source_ingress.as_deref(),
                overwrite_ingress.as_deref(),
                notify_agent.as_deref(),
                consumer_group.as_deref(),
            );
            c.post(&format!("channels/{id}/intakes"), body).await
        }
        Intake::Show { id } => c.get(&format!("channels/intakes/{id}")).await,
        Intake::Cancel { id, channel } => {
            let path = match channel {
                Some(channel) => cancel_path(c, channel, id).await?,
                None => format!("channels/intakes/{id}/cancel"),
            };
            c.post(&path, Value::Null).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::Parser;

    #[test]
    fn intake_create_parses_all_flags_and_locks_expire() {
        let cli = Cli::try_parse_from([
            "workshop",
            "channel",
            "intake",
            "create",
            "ops",
            "--to-chat",
            "oc_sample",
            "--target-open-id",
            "ou_alice",
            "--title",
            "Submit credential",
            "--summary",
            "One-time setup",
            "--field",
            "token:secret:SERVICE_TOKEN:required",
            "--field",
            "env:select(staging|prod):Environment:required",
            "--ttl",
            "600",
            "--notify-agent",
            "alice",
        ])
        .unwrap();
        let crate::Action::Channel(super::super::super::Channel::Intake(Intake::Create {
            channel,
            to_chat,
            target_open_id,
            title,
            summary,
            fields,
            ttl_secs,
            notify_agent,
            ..
        })) = cli.cmd
        else {
            panic!("expected intake create command");
        };
        assert_eq!(channel, "ops");
        assert_eq!(to_chat, "oc_sample");
        assert_eq!(target_open_id, "ou_alice");
        assert_eq!(fields.len(), 2);
        let body = build_create_body(
            &to_chat,
            &target_open_id,
            &title,
            summary.as_deref(),
            &fields,
            ttl_secs,
            None,
            None,
            notify_agent.as_deref(),
            None,
        );
        assert_eq!(body["ttl_secs"], 600);
        assert_eq!(body["on_timeout"], "expire");
        assert_eq!(body["notify_agent"], "alice");
    }

    #[test]
    fn intake_show_parses_id() {
        let cli =
            Cli::try_parse_from(["workshop", "channel", "intake", "show", "intake-1"]).unwrap();
        let crate::Action::Channel(super::super::super::Channel::Intake(Intake::Show { id })) =
            cli.cmd
        else {
            panic!("expected intake show command");
        };
        assert_eq!(id, "intake-1");
    }

    #[test]
    fn intake_create_includes_consumer_group() {
        let body = build_create_body(
            "oc_sample",
            "ou_alice",
            "Submit credential",
            None,
            &["token:secret:SERVICE_TOKEN:required".into()],
            600,
            None,
            None,
            None,
            Some("00000000-0000-0000-0000-000000000001"),
        );
        assert_eq!(
            body["consumer_group_id"],
            "00000000-0000-0000-0000-000000000001"
        );
    }
}
