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
    #[arg(long, value_name = "p2p|group")]
    pub chat_type: Option<String>,
    #[arg(long, value_name = "KEYWORD")]
    pub q: Option<String>,
    #[arg(long, value_name = "TAG")]
    pub tag: Option<String>,
    #[arg(long)]
    pub limit: Option<u32>,
    #[arg(long)]
    pub cursor: Option<String>,
    #[arg(long, value_name = "asc|desc")]
    pub order: Option<String>,
}

#[derive(Subcommand)]
pub enum Thread {
    List {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_name = "p2p|group")]
        chat_type: Option<String>,
        #[arg(long, value_name = "KEYWORD")]
        q: Option<String>,
        #[arg(long, value_name = "TAG")]
        tag: Option<String>,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    Tag {
        #[arg(value_name = "CHANNEL")]
        channel: String,
        #[arg(value_name = "CHAT_ID")]
        chat_id: String,
        #[arg(long, value_name = "T1,T2")]
        set: Option<String>,
        #[arg(long = "add", value_name = "TAG")]
        add: Vec<String>,
        #[arg(long = "remove", value_name = "TAG")]
        remove: Vec<String>,
    },
}

#[derive(Subcommand)]
pub enum Chat {
    Set {
        #[arg(value_name = "CHANNEL")]
        channel: String,
        #[arg(value_name = "CHAT_ID")]
        chat_id: String,
        #[arg(long, value_parser = ["project", "review", "alert", "team"])]
        kind: Option<String>,
        #[arg(long)]
        purpose: Option<String>,
        #[arg(long = "tag", value_name = "TAG")]
        tags: Vec<String>,
        #[arg(long)]
        clear_tags: bool,
        #[arg(long = "linked-group", value_name = "GROUP_ID")]
        linked_group: Option<String>,
        #[arg(long, value_parser = ["inferred", "verified"])]
        trust: Option<String>,
    },
    Show {
        #[arg(value_name = "CHANNEL")]
        channel: String,
        #[arg(value_name = "CHAT_ID")]
        chat_id: String,
    },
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
    if let Some(chat_type) = cmd.chat_type.as_deref().filter(|s| !s.trim().is_empty()) {
        query.push(format!("chat_type={}", encode_segment(chat_type.trim())));
    }
    if let Some(q) = cmd.q.as_deref().filter(|s| !s.trim().is_empty()) {
        query.push(format!("q={}", encode_segment(q.trim())));
    }
    if let Some(tag) = cmd.tag.as_deref().filter(|s| !s.trim().is_empty()) {
        query.push(format!("tag={}", encode_segment(tag.trim())));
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

async fn resolve_tag_update(
    c: &Client,
    id: Uuid,
    encoded: &str,
    set: Option<&str>,
    add: &[String],
    remove: &[String],
) -> Result<Vec<String>> {
    if let Some(raw) = set {
        return Ok(raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect());
    }
    if add.is_empty() && remove.is_empty() {
        return Err("pass --set, --add, or --remove".into());
    }
    let page = c
        .get(&format!("channels/{id}/threads?chat_id={encoded}"))
        .await?;
    let mut current: Vec<String> = page["threads"]
        .as_array()
        .and_then(|rows| rows.first())
        .and_then(|row| row["tags"].as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    for rem in remove {
        let needle = rem.trim().to_lowercase();
        current.retain(|t| t.to_lowercase() != needle);
    }
    for item in add {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let needle = trimmed.to_lowercase();
        if !current.iter().any(|t| t.to_lowercase() == needle) {
            current.push(trimmed.to_string());
        }
    }
    Ok(current)
}

pub async fn execute_thread(c: &Client, cmd: &Thread) -> Result {
    match cmd {
        Thread::List {
            target,
            chat_type,
            q,
            tag,
            limit,
            cursor,
        } => {
            let id = resolve_target(c, target).await?;
            let mut query = Vec::new();
            if let Some(chat_type) = chat_type.as_deref().filter(|s| !s.trim().is_empty()) {
                query.push(format!("chat_type={}", encode_segment(chat_type.trim())));
            }
            if let Some(q) = q.as_deref().filter(|s| !s.trim().is_empty()) {
                query.push(format!("q={}", encode_segment(q.trim())));
            }
            if let Some(tag) = tag.as_deref().filter(|s| !s.trim().is_empty()) {
                query.push(format!("tag={}", encode_segment(tag.trim())));
            }
            if let Some(limit) = limit {
                query.push(format!("limit={limit}"));
            }
            if let Some(cursor) = cursor.as_deref().filter(|s| !s.trim().is_empty()) {
                query.push(format!("cursor={}", encode_segment(cursor.trim())));
            }
            let path = format!("channels/{id}/threads");
            if query.is_empty() {
                c.get(&path).await
            } else {
                c.get(&format!("{path}?{}", query.join("&"))).await
            }
        }
        Thread::Tag {
            channel,
            chat_id,
            set,
            add,
            remove,
        } => {
            let id = resolve(c, channel).await?;
            let chat = chat_id.trim();
            if chat.is_empty() {
                return Err("chat_id required".into());
            }
            let encoded = encode_segment(chat);
            let tags = resolve_tag_update(c, id, &encoded, set.as_deref(), add, remove).await?;
            c.patch(
                &format!("channels/{id}/threads/{encoded}/tags"),
                json!({"tags": tags}),
            )
            .await
        }
    }
}

pub async fn execute_chat(c: &Client, cmd: &Chat) -> Result {
    match cmd {
        Chat::Set {
            channel,
            chat_id,
            kind,
            purpose,
            tags,
            clear_tags,
            linked_group,
            trust,
        } => {
            let id = resolve(c, channel).await?;
            let chat = chat_id.trim();
            if chat.is_empty() {
                return Err("chat_id required".into());
            }
            let encoded = encode_segment(chat);
            let mut body = serde_json::Map::new();
            if let Some(kind) = kind {
                body.insert("kind".into(), json!(kind));
            }
            if let Some(purpose) = purpose {
                body.insert("purpose".into(), json!(purpose));
            }
            if *clear_tags {
                body.insert("tags".into(), json!([]));
            } else if !tags.is_empty() {
                body.insert("tags".into(), json!(tags));
            }
            if let Some(group) = linked_group {
                let gid = group::resolve_group(c, group).await?;
                body.insert("linked_group_id".into(), json!(gid));
            }
            body.insert(
                "trust".into(),
                json!(trust.as_deref().unwrap_or("verified")),
            );
            c.patch(
                &format!("channels/{id}/threads/{encoded}/profile"),
                Value::Object(body),
            )
            .await
        }
        Chat::Show { channel, chat_id } => {
            let id = resolve(c, channel).await?;
            let chat = chat_id.trim();
            if chat.is_empty() {
                return Err("chat_id required".into());
            }
            let encoded = encode_segment(chat);
            let page = c
                .get(&format!("channels/{id}/threads?chat_id={encoded}"))
                .await?;
            if let Some(row) = page["threads"].as_array().and_then(|rows| rows.first()) {
                return Ok(show_chat_payload(row));
            }
            Ok(json!({"chat_id": chat, "chat_profile": null, "tags": []}))
        }
    }
}

fn show_chat_payload(row: &Value) -> Value {
    json!({
        "chat_id": row["chat_id"],
        "chat_name": row["chat_name"],
        "chat_type": row["chat_type"],
        "tags": row["tags"],
        "chat_profile": row["chat_profile"],
        "peer_profile": row["peer_profile"],
    })
}
