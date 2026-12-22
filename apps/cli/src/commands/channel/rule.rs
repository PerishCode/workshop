use super::*;
use serde_json::Map;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum ActionKind {
    #[value(name = "static_reply", alias = "static-reply")]
    StaticReply,
    #[value(name = "drop_silent", alias = "drop-silent")]
    DropSilent,
    #[value(name = "pass_to_breaker", alias = "pass-to-breaker")]
    PassToBreaker,
}

#[derive(Args)]
pub struct AddArgs {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, value_enum, default_value_t = ActionKind::StaticReply)]
    pub action: ActionKind,
    #[arg(long)]
    pub priority: Option<i32>,
    #[arg(long)]
    pub disabled: bool,
    #[arg(long)]
    pub chat_type: Option<String>,
    #[arg(long)]
    pub chat_id: Option<String>,
    #[arg(long)]
    pub sender_id: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    pub prefix: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    pub keyword: Option<String>,
    #[arg(long = "reply-text", alias = "text", allow_hyphen_values = true)]
    pub reply_text: Option<String>,
    #[arg(long)]
    pub card_json: Option<String>,
    #[arg(long)]
    pub cooldown: Option<u64>,
}

#[derive(Args)]
pub struct UpdateArgs {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, value_name = "RULE_ID")]
    pub rule: Uuid,
    #[arg(long, value_enum)]
    pub action: Option<ActionKind>,
    #[arg(long)]
    pub priority: Option<i32>,
    #[arg(long)]
    pub enabled: Option<bool>,
    #[arg(long, conflicts_with = "clear_chat_type")]
    pub chat_type: Option<String>,
    #[arg(long)]
    pub clear_chat_type: bool,
    #[arg(long, conflicts_with = "clear_chat_id")]
    pub chat_id: Option<String>,
    #[arg(long)]
    pub clear_chat_id: bool,
    #[arg(long, conflicts_with = "clear_sender_id")]
    pub sender_id: Option<String>,
    #[arg(long)]
    pub clear_sender_id: bool,
    #[arg(long, allow_hyphen_values = true, conflicts_with = "clear_prefix")]
    pub prefix: Option<String>,
    #[arg(long)]
    pub clear_prefix: bool,
    #[arg(long, allow_hyphen_values = true, conflicts_with = "clear_keyword")]
    pub keyword: Option<String>,
    #[arg(long)]
    pub clear_keyword: bool,
    #[arg(long = "reply-text", alias = "text", allow_hyphen_values = true)]
    pub reply_text: Option<String>,
    #[arg(long)]
    pub card_json: Option<String>,
    #[arg(long)]
    pub cooldown: Option<u64>,
}

#[derive(Subcommand)]
pub enum Rule {
    List {
        #[command(flatten)]
        target: Target,
    },
    Add(AddArgs),
    Update(UpdateArgs),
    Remove {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_name = "RULE_ID")]
        rule: Uuid,
    },
}

fn action_value(
    kind: ActionKind,
    reply_text: Option<&str>,
    card_json: Option<&str>,
) -> Result<Value> {
    match kind {
        ActionKind::StaticReply => {
            let card = match card_json {
                Some(raw) => Some(serde_json::from_str::<Value>(raw)?),
                None => None,
            };
            let mut obj = Map::new();
            obj.insert("type".into(), json!("static_reply"));
            if let Some(text) = reply_text {
                obj.insert("text".into(), json!(text));
            }
            if let Some(card_val) = card {
                obj.insert("card_json".into(), card_val);
            }
            Ok(Value::Object(obj))
        }
        ActionKind::DropSilent => Ok(json!({ "type": "drop_silent" })),
        ActionKind::PassToBreaker => Ok(json!({ "type": "pass_to_breaker" })),
    }
}

fn insert_opt_str(body: &mut Map<String, Value>, key: &str, value: Option<&str>) {
    if let Some(v) = value {
        body.insert(key.into(), json!(v));
    }
}

fn insert_clear_or_str(
    body: &mut Map<String, Value>,
    key: &str,
    clear_key: &str,
    value: Option<&str>,
    clear: bool,
) {
    if clear {
        body.insert(clear_key.into(), json!(true));
    } else if let Some(v) = value {
        body.insert(key.into(), json!(v));
    }
}

fn add_body(args: &AddArgs) -> Result<Value> {
    let mut body = Map::new();
    body.insert(
        "action".into(),
        action_value(
            args.action,
            args.reply_text.as_deref(),
            args.card_json.as_deref(),
        )?,
    );
    if let Some(v) = args.priority {
        body.insert("priority".into(), json!(v));
    }
    if args.disabled {
        body.insert("enabled".into(), json!(false));
    }
    insert_opt_str(&mut body, "chat_type", args.chat_type.as_deref());
    insert_opt_str(&mut body, "chat_id", args.chat_id.as_deref());
    insert_opt_str(&mut body, "sender_id", args.sender_id.as_deref());
    insert_opt_str(&mut body, "prefix", args.prefix.as_deref());
    insert_opt_str(&mut body, "keyword", args.keyword.as_deref());
    if let Some(v) = args.cooldown {
        body.insert("cooldown_secs".into(), json!(v));
    }
    Ok(Value::Object(body))
}

fn update_body(args: &UpdateArgs) -> Result<Value> {
    let mut body = Map::new();
    if let Some(v) = args.priority {
        body.insert("priority".into(), json!(v));
    }
    if let Some(v) = args.enabled {
        body.insert("enabled".into(), json!(v));
    }
    insert_clear_or_str(
        &mut body,
        "chat_type",
        "clear_chat_type",
        args.chat_type.as_deref(),
        args.clear_chat_type,
    );
    insert_clear_or_str(
        &mut body,
        "chat_id",
        "clear_chat_id",
        args.chat_id.as_deref(),
        args.clear_chat_id,
    );
    insert_clear_or_str(
        &mut body,
        "sender_id",
        "clear_sender_id",
        args.sender_id.as_deref(),
        args.clear_sender_id,
    );
    insert_clear_or_str(
        &mut body,
        "prefix",
        "clear_prefix",
        args.prefix.as_deref(),
        args.clear_prefix,
    );
    insert_clear_or_str(
        &mut body,
        "keyword",
        "clear_keyword",
        args.keyword.as_deref(),
        args.clear_keyword,
    );
    if args.action.is_some() || args.reply_text.is_some() || args.card_json.is_some() {
        let kind = args.action.unwrap_or(ActionKind::StaticReply);
        body.insert(
            "action".into(),
            action_value(kind, args.reply_text.as_deref(), args.card_json.as_deref())?,
        );
    }
    if let Some(v) = args.cooldown {
        body.insert("cooldown_secs".into(), json!(v));
    }
    Ok(Value::Object(body))
}

pub async fn execute(c: &Client, cmd: &Rule) -> Result {
    match cmd {
        Rule::List { target } => {
            let id = resolve_target(c, target).await?;
            c.get(&format!("channels/{id}/rules")).await
        }
        Rule::Add(args) => {
            let id = resolve_target(c, &args.target).await?;
            c.post(&format!("channels/{id}/rules"), add_body(args)?)
                .await
        }
        Rule::Update(args) => {
            let id = resolve_target(c, &args.target).await?;
            let body = update_body(args)?;
            c.patch(&format!("channels/{id}/rules/{}", args.rule), body)
                .await
        }
        Rule::Remove { target, rule } => {
            let id = resolve_target(c, target).await?;
            c.delete(&format!("channels/{id}/rules/{rule}")).await
        }
    }
}
