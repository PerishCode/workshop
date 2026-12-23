use super::*;
use serde_json::Map;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Filter {
    #[value(name = "any")]
    Any,
    #[value(name = "p2p")]
    P2p,
    #[value(name = "group")]
    Group,
}

impl Filter {
    fn wire(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::P2p => "p2p",
            Self::Group => "group",
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Feed {
    #[value(name = "post_and_wake", alias = "post-and-wake")]
    PostAndWake,
    #[value(name = "post_only", alias = "post-only")]
    PostOnly,
    #[value(name = "buffer_only", alias = "buffer-only")]
    BufferOnly,
}

impl Feed {
    fn wire(self) -> &'static str {
        match self {
            Self::PostAndWake => "post_and_wake",
            Self::PostOnly => "post_only",
            Self::BufferOnly => "buffer_only",
        }
    }
}

#[derive(Subcommand)]
pub enum Route {
    List {
        #[command(flatten)]
        target: Target,
    },
    Add {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_name = "GROUP_ID")]
        group: String,
        #[arg(long, value_enum)]
        chat_filter: Option<Filter>,
        #[arg(long = "chat-id")]
        chat_ids: Vec<String>,
        #[arg(long = "sender-id")]
        sender_ids: Vec<String>,
        #[arg(long)]
        require_mention: bool,
        #[arg(long, value_enum)]
        feed_mode: Option<Feed>,
        #[arg(long)]
        ack_onit: bool,
        #[arg(long)]
        live_status: bool,
        #[arg(long)]
        allow_wake: bool,
        #[arg(long)]
        disabled: bool,
        #[arg(long)]
        target_agent: Option<String>,
        #[arg(long)]
        burst_window_ms: Option<u64>,
        #[arg(long)]
        context_limit: Option<usize>,
        #[arg(long = "signal-pattern")]
        signal_patterns: Vec<String>,
        #[arg(long)]
        signal_cooldown_secs: Option<u64>,
    },
    Update {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_name = "ROUTE_ID")]
        route: Uuid,
        #[arg(long, value_name = "GROUP_ID")]
        group: Option<String>,
        #[arg(long, value_enum)]
        chat_filter: Option<Filter>,
        #[arg(long = "chat-id", conflicts_with = "clear_chat_ids")]
        chat_ids: Vec<String>,
        #[arg(long)]
        clear_chat_ids: bool,
        #[arg(long = "sender-id", conflicts_with = "clear_sender_ids")]
        sender_ids: Vec<String>,
        #[arg(long)]
        clear_sender_ids: bool,
        #[arg(long)]
        require_mention: Option<bool>,
        #[arg(long, value_enum)]
        feed_mode: Option<Feed>,
        #[arg(long)]
        ack_onit: Option<bool>,
        #[arg(long)]
        live_status: Option<bool>,
        #[arg(long)]
        allow_wake: Option<bool>,
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long)]
        target_agent: Option<String>,
        #[arg(long)]
        burst_window_ms: Option<u64>,
        #[arg(long)]
        context_limit: Option<usize>,
        #[arg(long = "signal-pattern")]
        signal_patterns: Option<Vec<String>>,
        #[arg(long)]
        signal_cooldown_secs: Option<u64>,
    },
    Remove {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_name = "ROUTE_ID")]
        route: Uuid,
    },
}

fn add_body(
    target_group_id: Uuid,
    chat_filter: Option<Filter>,
    chat_ids: &[String],
    sender_ids: &[String],
    require_mention: bool,
    feed_mode: Option<Feed>,
    ack_onit: bool,
    live_status: bool,
    allow_wake: bool,
    disabled: bool,
    target_agent: Option<&str>,
    burst_window_ms: Option<u64>,
    context_limit: Option<usize>,
    signal_patterns: &[String],
    signal_cooldown_secs: Option<u64>,
) -> Value {
    let mut body = Map::new();
    body.insert("target_group_id".into(), json!(target_group_id));
    if let Some(v) = chat_filter {
        body.insert("chat_filter".into(), json!(v.wire()));
    }
    if !chat_ids.is_empty() {
        body.insert("chat_ids".into(), json!(chat_ids));
    }
    if !sender_ids.is_empty() {
        body.insert("sender_ids".into(), json!(sender_ids));
    }
    if require_mention {
        body.insert("require_mention".into(), json!(true));
    }
    if let Some(v) = feed_mode {
        body.insert("feed_mode".into(), json!(v.wire()));
    }
    if ack_onit {
        body.insert("ack_onit".into(), json!(true));
    }
    if live_status {
        body.insert("live_status".into(), json!(true));
    }
    if allow_wake {
        body.insert("allow_wake".into(), json!(true));
    }
    if disabled {
        body.insert("enabled".into(), json!(false));
    }
    if let Some(value) = target_agent {
        body.insert("target_agent".into(), json!(value));
    }
    if let Some(value) = burst_window_ms {
        body.insert("burst_window_ms".into(), json!(value));
    }
    if let Some(value) = context_limit {
        body.insert("context_limit".into(), json!(value));
    }
    if !signal_patterns.is_empty() {
        body.insert("signal_patterns".into(), json!(signal_patterns));
    }
    if let Some(value) = signal_cooldown_secs {
        body.insert("signal_cooldown_secs".into(), json!(value));
    }
    Value::Object(body)
}

fn update_body(
    target_group_id: Option<Uuid>,
    chat_filter: Option<Filter>,
    chat_ids: &[String],
    clear_chat_ids: bool,
    sender_ids: &[String],
    clear_sender_ids: bool,
    require_mention: Option<bool>,
    feed_mode: Option<Feed>,
    ack_onit: Option<bool>,
    live_status: Option<bool>,
    allow_wake: Option<bool>,
    enabled: Option<bool>,
    target_agent: Option<&str>,
    burst_window_ms: Option<u64>,
    context_limit: Option<usize>,
    signal_patterns: Option<&Vec<String>>,
    signal_cooldown_secs: Option<u64>,
) -> Value {
    let mut body = Map::new();
    if let Some(gid) = target_group_id {
        body.insert("target_group_id".into(), json!(gid));
    }
    if let Some(v) = chat_filter {
        body.insert("chat_filter".into(), json!(v.wire()));
    }
    if clear_chat_ids {
        body.insert("chat_ids".into(), json!([]));
    } else if !chat_ids.is_empty() {
        body.insert("chat_ids".into(), json!(chat_ids));
    }
    if clear_sender_ids {
        body.insert("sender_ids".into(), json!([]));
    } else if !sender_ids.is_empty() {
        body.insert("sender_ids".into(), json!(sender_ids));
    }
    if let Some(v) = require_mention {
        body.insert("require_mention".into(), json!(v));
    }
    if let Some(v) = feed_mode {
        body.insert("feed_mode".into(), json!(v.wire()));
    }
    if let Some(v) = ack_onit {
        body.insert("ack_onit".into(), json!(v));
    }
    if let Some(v) = live_status {
        body.insert("live_status".into(), json!(v));
    }
    if let Some(v) = allow_wake {
        body.insert("allow_wake".into(), json!(v));
    }
    if let Some(v) = enabled {
        body.insert("enabled".into(), json!(v));
    }
    if let Some(value) = target_agent {
        body.insert("target_agent".into(), json!(value));
    }
    if let Some(value) = burst_window_ms {
        body.insert("burst_window_ms".into(), json!(value));
    }
    if let Some(value) = context_limit {
        body.insert("context_limit".into(), json!(value));
    }
    if let Some(value) = signal_patterns {
        body.insert("signal_patterns".into(), json!(value));
    }
    if let Some(value) = signal_cooldown_secs {
        body.insert("signal_cooldown_secs".into(), json!(value));
    }
    Value::Object(body)
}

pub async fn execute(c: &Client, cmd: &Route) -> Result {
    match cmd {
        Route::List { target } => {
            let id = resolve_target(c, target).await?;
            c.get(&format!("channels/{id}/routes")).await
        }
        Route::Add {
            target,
            group,
            chat_filter,
            chat_ids,
            sender_ids,
            require_mention,
            feed_mode,
            ack_onit,
            allow_wake,
            disabled,
            target_agent,
            burst_window_ms,
            context_limit,
            signal_patterns,
            signal_cooldown_secs,
            live_status,
        } => {
            let id = resolve_target(c, target).await?;
            let gid = group::resolve_group(c, group).await?;
            let body = add_body(
                gid,
                *chat_filter,
                chat_ids,
                sender_ids,
                *require_mention,
                *feed_mode,
                *ack_onit,
                *live_status,
                *allow_wake,
                *disabled,
                target_agent.as_deref(),
                *burst_window_ms,
                *context_limit,
                signal_patterns,
                *signal_cooldown_secs,
            );
            c.post(&format!("channels/{id}/routes"), body).await
        }
        Route::Update {
            target,
            route,
            group,
            chat_filter,
            chat_ids,
            clear_chat_ids,
            sender_ids,
            clear_sender_ids,
            require_mention,
            feed_mode,
            ack_onit,
            allow_wake,
            enabled,
            target_agent,
            burst_window_ms,
            context_limit,
            signal_patterns,
            signal_cooldown_secs,
            live_status,
        } => {
            let id = resolve_target(c, target).await?;
            let gid = match group.as_deref() {
                Some(raw) => Some(group::resolve_group(c, raw).await?),
                None => None,
            };
            let body = update_body(
                gid,
                *chat_filter,
                chat_ids,
                *clear_chat_ids,
                sender_ids,
                *clear_sender_ids,
                *require_mention,
                *feed_mode,
                *ack_onit,
                *live_status,
                *allow_wake,
                *enabled,
                target_agent.as_deref(),
                *burst_window_ms,
                *context_limit,
                signal_patterns.as_ref(),
                *signal_cooldown_secs,
            );
            c.patch(&format!("channels/{id}/routes/{route}"), body)
                .await
        }
        Route::Remove { target, route } => {
            let id = resolve_target(c, target).await?;
            c.delete(&format!("channels/{id}/routes/{route}")).await
        }
    }
}
