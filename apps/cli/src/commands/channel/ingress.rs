use super::*;

#[derive(Subcommand)]
pub enum Ingress {
    List {
        #[arg(long, value_name = "NAME|UUID")]
        channel: Option<String>,
        #[arg(long, value_name = "GROUP_ID")]
        group: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
    },
    Show {
        #[arg(value_name = "INGRESS_ID", conflicts_with = "ingress")]
        target: Option<Uuid>,
        #[arg(long, alias = "id", value_name = "UUID")]
        ingress: Option<Uuid>,
    },
}

async fn list(
    c: &Client,
    channel: Option<&str>,
    group: Option<&str>,
    limit: Option<usize>,
) -> Result {
    let mut query = Vec::new();
    if let Some(raw) = channel {
        let cid = resolve(c, raw).await?;
        query.push(format!("channel_id={cid}"));
    }
    if let Some(raw) = group {
        let gid = group::resolve_group(c, raw).await?;
        query.push(format!("group_id={gid}"));
    }
    if let Some(n) = limit {
        query.push(format!("limit={n}"));
    }
    if query.is_empty() {
        return c.get("channels/ingress").await;
    }
    let path = format!("channels/ingress?{}", query.join("&"));
    c.get(&path).await
}

pub async fn execute(c: &Client, cmd: &Ingress) -> Result {
    match cmd {
        Ingress::List {
            channel,
            group,
            limit,
        } => list(c, channel.as_deref(), group.as_deref(), *limit).await,
        Ingress::Show { target, ingress } => {
            let id = target
                .or(*ingress)
                .ok_or("missing ingress id (pass <INGRESS_ID> or --ingress <UUID>)")?;
            c.get(&format!("channels/ingress/{id}")).await
        }
    }
}

#[derive(Args)]
pub struct Threads {
    #[command(flatten)]
    pub target: Target,
    #[arg(long, value_name = "CHAT_ID")]
    pub chat: Option<String>,
    #[arg(long, value_name = "THREAD_ID")]
    pub thread: Option<String>,
    #[arg(long)]
    pub limit: Option<u32>,
    #[arg(long)]
    pub cursor: Option<String>,
    #[arg(long, value_name = "asc|desc")]
    pub order: Option<String>,
}

fn encode_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

pub async fn execute_threads(c: &Client, cmd: &Threads) -> Result {
    let id = resolve_target(c, &cmd.target).await?;
    let mut query = Vec::new();
    if let Some(limit) = cmd.limit {
        query.push(format!("limit={limit}"));
    }
    if let Some(cursor) = cmd.cursor.as_deref().filter(|s| !s.trim().is_empty()) {
        query.push(format!("cursor={}", encode_segment(cursor.trim())));
    }
    let path = if let Some(chat) = cmd.chat.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Some(thread) = cmd.thread.as_deref().filter(|s| !s.trim().is_empty()) {
            query.push(format!("thread_id={}", encode_segment(thread.trim())));
        }
        if let Some(order) = cmd.order.as_deref().filter(|s| !s.trim().is_empty()) {
            query.push(format!("order={}", encode_segment(order.trim())));
        }
        format!("channels/{id}/threads/{}", encode_segment(chat.trim()))
    } else {
        format!("channels/{id}/threads")
    };
    if query.is_empty() {
        c.get(&path).await
    } else {
        c.get(&format!("{path}?{}", query.join("&"))).await
    }
}
