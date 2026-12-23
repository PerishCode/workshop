use super::*;
use crate::commands::group::resolve_group;

#[derive(Subcommand)]
pub enum Secretary {
    Snapshot(snapshot::Snapshot),
    Pulse {
        #[arg(long)]
        ack: bool,
        #[arg(long)]
        no_quota: bool,
    },
    Config {
        #[arg(long)]
        group: Option<String>,
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        alert_on_decide: bool,
        #[arg(long)]
        no_alert_on_decide: bool,
    },
    Radar {
        #[arg(long)]
        include_quota: bool,
    },
    Dispatch {
        #[arg(long,aliases=["target","group"])]
        to: String,
        #[arg(long, allow_hyphen_values = true)]
        summary: String,
        #[arg(long, allow_hyphen_values = true)]
        body: Option<String>,
        #[arg(long, conflicts_with = "body")]
        body_file: Option<PathBuf>,
        #[arg(long)]
        source_ingress: Option<Uuid>,
        #[arg(long)]
        from_material: Vec<String>,
        #[arg(long, default_value = "when_idle")]
        trigger: String,
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        auto_deliver: bool,
        #[arg(long, conflicts_with = "auto_deliver")]
        review: bool,
        #[arg(long)]
        wake: bool,
        #[arg(long, conflicts_with = "wake")]
        no_wake: bool,
        #[arg(long, allow_hyphen_values = true)]
        note: Option<String>,
        #[arg(long, requires = "source_ingress")]
        preauthorized_reply: bool,
        #[arg(long)]
        reply_agent: Option<Uuid>,
    },
    Dispatches {
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        to: Option<Uuid>,
    },
    Deliver {
        id: Uuid,
    },
    Cancel {
        id: Uuid,
    },
    Inspect {
        #[arg(long, value_name = "NAME|UUID")]
        group: String,
        #[arg(long)]
        force: bool,
    },
    Inspections {
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}
pub async fn execute(c: &Client, command: &Secretary) -> Result {
    match command {
        Secretary::Snapshot(args) => snapshot::execute(c, args).await,
        Secretary::Pulse { ack, no_quota } => {
            let mut query = Vec::new();
            if *ack {
                query.push("ack=true");
            }
            if *no_quota {
                query.push("include_quota=false");
            } else {
                query.push("include_quota=true");
            }
            let path = format!("secretary/pulse?{}", query.join("&"));
            c.get(&path).await
        }
        Secretary::Config {
            group,
            clear,
            alert_on_decide,
            no_alert_on_decide,
        } => {
            if is_config_read(
                group.as_deref(),
                *clear,
                *alert_on_decide,
                *no_alert_on_decide,
            ) {
                return c.get("settings/secretary").await;
            }
            let mut body = json!({});
            if *clear {
                body["group_id"] = Value::Null;
            } else if let Some(group) = group {
                body["group_id"] = json!(resolve_group(c, group).await?);
            }
            if *alert_on_decide {
                body["alert_on_decide"] = json!(true);
            }
            if *no_alert_on_decide {
                body["alert_on_decide"] = json!(false);
            }
            c.patch("settings/secretary", body).await
        }
        Secretary::Radar {
            include_quota: true,
        } => c.get("secretary/radar?include_quota=true").await,
        Secretary::Radar {
            include_quota: false,
        } => c.get("secretary/radar").await,
        Secretary::Dispatch {
            to,
            summary,
            body,
            body_file,
            source_ingress,
            from_material,
            trigger,
            after,
            auto_deliver,
            review,
            wake,
            no_wake,
            note,
            preauthorized_reply,
            reply_agent,
        } => {
            validate_preauth(*preauthorized_reply, *source_ingress)?;
            let to = resolve_group(c, to).await?;
            let source = env::var("WORKSHOP_GROUP_ID")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(to);
            let first_material = from_material.first().map(String::as_str);
            let body = resolve_text_or_material(
                c,
                source,
                body.as_deref(),
                body_file.as_deref(),
                first_material,
                "body",
            )
            .await?;
            if *review && trigger == "immediate" {
                return Err("immediate dispatch cannot be held for review".into());
            }
            let material_ids = from_material
                .iter()
                .filter_map(|value| value.parse::<Uuid>().ok())
                .collect::<Vec<_>>();
            let mut value = json!({"target_group_id":to,"summary":summary,"body":body,"material_ids":material_ids,"trigger":trigger,"auto_deliver":*auto_deliver || !*review,"wake_target":*wake || !*no_wake});
            if let Some(v) = after {
                apply_after(&mut value, v);
            }
            if let Some(v) = note {
                value["note"] = json!(v);
            }
            if let Some(v) = source_ingress {
                value["source_ingress_id"] = json!(v);
            }
            if *preauthorized_reply {
                value["preauthorized_reply"] = json!(true);
            }
            if let Some(v) = reply_agent {
                value["reply_agent_id"] = json!(v);
            }
            c.post("secretary/dispatches", value).await
        }
        Secretary::Dispatches { status, to } => {
            let mut path = "secretary/dispatches?".to_string();
            if let Some(v) = status {
                path.push_str(&format!("status={v}"));
            }
            if let Some(v) = to {
                path.push_str(&format!("&target_group_id={v}"));
            }
            c.get(&path).await
        }
        Secretary::Deliver { id } => {
            c.patch(
                &format!("secretary/dispatches/{id}"),
                json!({"action":"deliver"}),
            )
            .await
        }
        Secretary::Cancel { id } => {
            c.patch(
                &format!("secretary/dispatches/{id}"),
                json!({"action":"cancel"}),
            )
            .await
        }
        Secretary::Inspect { group, force } => {
            let id = resolve_group(c, group).await?;
            c.post("secretary/inspect", json!({"group_id": id, "force": force}))
                .await
        }
        Secretary::Inspections { limit } => {
            c.get(&format!("secretary/inspections?limit={limit}")).await
        }
    }
}

pub(super) async fn execute_feedback_sink(c: &Client, group: Option<&str>, clear: bool) -> Result {
    if clear {
        return c
            .patch("settings/feedback", json!({"group_id": null}))
            .await;
    }
    if let Some(raw) = group {
        let id = resolve_group(c, raw).await?;
        return c.patch("settings/feedback", json!({"group_id": id})).await;
    }
    c.get("settings/feedback").await
}

pub(super) async fn execute_hint(c: &Client, cmd: &super::Hint) -> Result {
    match cmd {
        super::Hint::Mute { group } => {
            c.post(&format!("groups/{group}/hint"), json!({"action": "mute"}))
                .await
        }
        super::Hint::Unmute { group } => {
            c.post(&format!("groups/{group}/hint"), json!({"action": "unmute"}))
                .await
        }
        super::Hint::Snooze {
            group,
            mins,
            until_human,
        } => {
            let body = if *until_human {
                json!({"action": "snooze", "until_human": true})
            } else if let Some(snooze_mins) = mins {
                json!({"action": "snooze", "snooze_mins": snooze_mins})
            } else {
                json!({"action": "snooze"})
            };
            c.post(&format!("groups/{group}/hint"), body).await
        }
        super::Hint::Cadence { group, cadence } => {
            c.post(
                &format!("groups/{group}/hint"),
                json!({"cadence": cadence.wire()}),
            )
            .await
        }
        super::Hint::Config {
            enabled,
            interval,
            condition,
            max_consecutive,
            message,
        } => {
            let mut body = serde_json::Map::new();
            if let Some(v) = enabled {
                body.insert("enabled".into(), json!(v));
            }
            if let Some(v) = interval {
                body.insert("interval_mins".into(), json!(v));
            }
            if let Some(v) = condition {
                body.insert("condition".into(), json!(v));
            }
            if let Some(v) = max_consecutive {
                body.insert("max_consecutive".into(), json!(v));
            }
            if let Some(v) = message {
                body.insert("message".into(), json!(v));
            }
            if body.is_empty() {
                c.get("settings/hint").await
            } else {
                c.patch("settings/hint", Value::Object(body)).await
            }
        }
    }
}

const WAKE_WATCHER_HINT: &str = "For short-interval polling alarms targeting non-leaf seats (system:leader / secretary:deputy / secretary:envoy), prefer delegating to a 1x pi-light watcher (workshop scout / --template pi-light) that wakes the non-leaf only on state transitions.";

#[derive(Subcommand)]
pub enum Wake {
    #[command(
        about = "Schedule a wake alarm for a seat",
        after_help = WAKE_WATCHER_HINT
    )]
    Set {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: String,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long, conflicts_with = "at")]
        r#in: Option<String>,
        #[arg(long, alias = "after", conflicts_with = "in")]
        at: Option<String>,
        #[arg(long, aliases=["reason","body"],allow_hyphen_values = true)]
        note: String,
    },
    List {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: String,
        #[arg(long)]
        status: Option<String>,
    },
    Cancel {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: String,
        id: Uuid,
    },
}

async fn wake_agent(c: &Client, group: Uuid, value: &str) -> Result<String> {
    if let Ok(uuid) = value.parse::<Uuid>() {
        return Ok(uuid.to_string());
    }
    let detail = c
        .get(&format!("groups/{group}?turns_limit=0&posts_limit=0"))
        .await?;
    detail["agents"]
        .as_array()
        .and_then(|items| named_agent(items, value))
        .and_then(|a| a["id"].as_str())
        .map(str::to_owned)
        .ok_or("agent not found".into())
}
fn named_agent<'a>(items: &'a [Value], value: &str) -> Option<&'a Value> {
    items.iter().find(|a| {
        a["retired_at"].is_null()
            && a["name"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(value))
    })
}
pub async fn execute_wake(c: &Client, command: &Wake) -> Result {
    match command {
        Wake::Set {
            group,
            agent,
            r#in,
            at,
            note,
        } => {
            let id = resolve_group(c, group).await?;
            let mut data = json!({"note": note});
            if let Some(raw) = r#in {
                data["delay_secs"] = json!(parse_duration(raw)?);
            }
            if let Some(value) = at {
                data["wake_at"] = wake_value(value);
            }
            if let Some(value) = agent {
                data["agent_id"] = json!(wake_agent(c, id, value).await?);
            }
            c.post(&format!("groups/{id}/wakes"), data).await
        }
        Wake::List { group, status } => {
            let id = resolve_group(c, group).await?;
            let suffix = status
                .as_ref()
                .map(|v| format!("?status={v}"))
                .unwrap_or_default();
            c.get(&format!("groups/{id}/wakes{suffix}")).await
        }
        Wake::Cancel { group, id } => {
            let group_id = resolve_group(c, group).await?;
            c.delete(&format!("groups/{group_id}/wakes/{id}")).await
        }
    }
}

fn apply_after(value: &mut Value, raw: &str) {
    if let Ok(secs) = parse_duration(raw) {
        value["deliver_after"] = json!(duration_stamp(secs));
    } else {
        value["deliver_after"] = json!(raw);
    }
}

fn duration_stamp(secs: u64) -> String {
    (time::OffsetDateTime::now_utc() + time::Duration::seconds(secs as i64))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn validate_preauth(preauthorized_reply: bool, source_ingress: Option<Uuid>) -> Result<()> {
    if preauthorized_reply && source_ingress.is_none() {
        return Err("--preauthorized-reply requires --source-ingress".into());
    }
    Ok(())
}

fn is_config_read(
    group: Option<&str>,
    clear: bool,
    alert_on_decide: bool,
    no_alert_on_decide: bool,
) -> bool {
    group.is_none() && !clear && !alert_on_decide && !no_alert_on_decide
}

fn parse_duration(raw: &str) -> Result<u64> {
    let raw = raw.trim().trim_start_matches('+');
    let (number, unit) = raw
        .split_at_checked(raw.len().saturating_sub(1))
        .ok_or("invalid duration")?;
    let value: u64 = number.parse()?;
    value
        .checked_mul(match unit {
            "s" => 1,
            "m" => 60,
            "h" => 3600,
            "d" => 86400,
            _ => return Err("duration must end in s, m, h, or d".into()),
        })
        .filter(|v| *v <= 3153600000)
        .ok_or_else(|| "duration out of range".into())
}

fn parse_relative(raw: &str) -> Result<u64> {
    parse_duration(raw)
}

fn wake_value(raw: &str) -> Value {
    parse_relative(raw).map_or_else(|_| json!(raw), |secs| json!(duration_stamp(secs)))
}

#[cfg(test)]
mod tests {
    use super::{is_config_read, parse_duration};

    #[test]
    fn config_read_only_when_no_mutations_requested() {
        assert!(is_config_read(None, false, false, false));
        assert!(!is_config_read(Some("Desk"), false, false, false));
        assert!(!is_config_read(None, true, false, false));
        assert!(!is_config_read(None, false, true, false));
        assert!(!is_config_read(None, false, false, true));
    }

    #[test]
    fn parses_relative_durations() {
        assert_eq!(parse_duration("30s").unwrap(), 30);
        assert_eq!(parse_duration("15m").unwrap(), 900);
        assert_eq!(parse_duration("2h").unwrap(), 7200);
        assert_eq!(parse_duration("1d").unwrap(), 86400);
        assert!(parse_duration("10w").is_err());
    }

    #[test]
    fn wake_set_help_mentions_pi_light_watcher() {
        assert!(super::WAKE_WATCHER_HINT.contains("1x pi-light"));
        assert!(super::WAKE_WATCHER_HINT.contains("workshop scout"));
        assert!(super::WAKE_WATCHER_HINT.contains("--template pi-light"));
        assert!(super::WAKE_WATCHER_HINT.contains("system:leader"));
        assert!(super::WAKE_WATCHER_HINT.contains("secretary:deputy"));
        assert!(super::WAKE_WATCHER_HINT.contains("secretary:envoy"));
    }

    #[test]
    fn dispatch_preauth_requires_source_ingress() {
        assert!(super::validate_preauth(true, None).is_err());
        assert!(super::validate_preauth(true, Some(uuid::Uuid::new_v4())).is_ok());
        assert!(super::validate_preauth(false, None).is_ok());
    }
}
