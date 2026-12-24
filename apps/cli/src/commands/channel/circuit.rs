use super::*;
use serde_json::Map;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum BreakerMode {
    #[value(name = "open")]
    Open,
    #[value(name = "auto")]
    Auto,
    #[value(name = "closed", alias = "close")]
    Closed,
}

impl BreakerMode {
    fn wire(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Auto => "auto",
            Self::Closed => "closed",
        }
    }
}

#[derive(Args)]
pub struct SetArgs {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, value_enum)]
    pub mode: Option<BreakerMode>,
    #[arg(long)]
    pub per_sender_limit: Option<u32>,
    #[arg(long)]
    pub per_sender_window: Option<u64>,
    #[arg(long)]
    pub per_chat_limit: Option<u32>,
    #[arg(long)]
    pub per_chat_window: Option<u64>,
    #[arg(long)]
    pub per_channel_limit: Option<u32>,
    #[arg(long)]
    pub per_channel_window: Option<u64>,
    #[arg(long)]
    pub global_limit: Option<u32>,
    #[arg(long)]
    pub global_window: Option<u64>,
    #[arg(long)]
    pub cooldown: Option<u64>,
    #[arg(long)]
    pub quota_floor: Option<f64>,
    #[arg(
        long,
        allow_hyphen_values = true,
        conflicts_with = "clear_degrade_reply"
    )]
    pub degrade_reply: Option<String>,
    #[arg(long)]
    pub clear_degrade_reply: bool,
    #[arg(long, conflicts_with = "no_silent_degrade")]
    pub silent_degrade: bool,
    #[arg(long, conflicts_with = "silent_degrade")]
    pub no_silent_degrade: bool,
    #[arg(
        long,
        allow_hyphen_values = true,
        conflicts_with = "clear_quarantine_reply"
    )]
    pub quarantine_reply: Option<String>,
    #[arg(long)]
    pub clear_quarantine_reply: bool,
    #[arg(long)]
    pub reply_cooldown: Option<u64>,
}

#[derive(Subcommand)]
pub enum Circuit {
    Show {
        #[command(flatten)]
        target: Target,
    },
    Set(SetArgs),
    Open {
        #[command(flatten)]
        target: Target,
    },
    Auto {
        #[command(flatten)]
        target: Target,
    },
    Close {
        #[command(flatten)]
        target: Target,
    },
}

fn insert_u32(body: &mut Map<String, Value>, key: &str, value: Option<u32>) {
    if let Some(v) = value {
        body.insert(key.into(), json!(v));
    }
}

fn insert_u64(body: &mut Map<String, Value>, key: &str, value: Option<u64>) {
    if let Some(v) = value {
        body.insert(key.into(), json!(v));
    }
}

fn set_body(args: &SetArgs) -> Value {
    let mut body = Map::new();
    if let Some(v) = args.mode {
        body.insert("mode".into(), json!(v.wire()));
    }
    insert_u32(&mut body, "per_sender_limit", args.per_sender_limit);
    insert_u64(&mut body, "per_sender_window_secs", args.per_sender_window);
    insert_u32(&mut body, "per_chat_limit", args.per_chat_limit);
    insert_u64(&mut body, "per_chat_window_secs", args.per_chat_window);
    insert_u32(&mut body, "per_channel_limit", args.per_channel_limit);
    insert_u64(
        &mut body,
        "per_channel_window_secs",
        args.per_channel_window,
    );
    insert_u32(&mut body, "global_limit", args.global_limit);
    insert_u64(&mut body, "global_window_secs", args.global_window);
    insert_u64(&mut body, "cooldown_secs", args.cooldown);
    if let Some(v) = args.quota_floor {
        body.insert("quota_floor_pct".into(), json!(v));
    }
    if args.clear_degrade_reply {
        body.insert("clear_degrade_reply".into(), json!(true));
    } else if let Some(v) = args.degrade_reply.as_deref() {
        body.insert("degrade_reply".into(), json!(v));
    }
    if args.silent_degrade {
        body.insert("silent_degrade".into(), json!(true));
    } else if args.no_silent_degrade {
        body.insert("silent_degrade".into(), json!(false));
    }
    if args.clear_quarantine_reply {
        body.insert("clear_quarantine_reply".into(), json!(true));
    } else if let Some(v) = args.quarantine_reply.as_deref() {
        body.insert("quarantine_reply".into(), json!(v));
    }
    insert_u64(&mut body, "reply_cooldown_secs", args.reply_cooldown);
    Value::Object(body)
}

pub async fn execute(c: &Client, cmd: &Circuit) -> Result {
    match cmd {
        Circuit::Show { target } => {
            let id = resolve_target(c, target).await?;
            c.get(&format!("channels/{id}/circuit")).await
        }
        Circuit::Set(args) => {
            let id = resolve_target(c, &args.target).await?;
            c.patch(&format!("channels/{id}/circuit"), set_body(args))
                .await
        }
        Circuit::Open { target } => {
            let id = resolve_target(c, target).await?;
            c.patch(&format!("channels/{id}/circuit"), json!({"mode": "open"}))
                .await
        }
        Circuit::Auto { target } => {
            let id = resolve_target(c, target).await?;
            c.patch(&format!("channels/{id}/circuit"), json!({"mode": "auto"}))
                .await
        }
        Circuit::Close { target } => {
            let id = resolve_target(c, target).await?;
            c.patch(&format!("channels/{id}/circuit"), json!({"mode": "closed"}))
                .await
        }
    }
}
