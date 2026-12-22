use super::*;

pub mod interact;
pub mod signal;
pub use interact::Interact;
pub use signal::{Report, Signal, execute_report, execute_signal};

#[derive(Subcommand)]
pub enum Board {
    Post {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, allow_hyphen_values = true, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long, value_name = "PATH")]
        body_file: Option<PathBuf>,
        #[arg(long, value_name = "ID|NAME")]
        from_material: Option<String>,
        #[arg(
            long,
            alias = "author-agent-id",
            alias = "agent",
            env = "WORKSHOP_AGENT_ID",
            value_name = "NAME|UUID"
        )]
        author: Option<String>,
        #[arg(long)]
        author_label: Option<String>,
        #[arg(long = "mention", num_args = 1..)]
        mentions: Vec<String>,
        #[arg(long = "material", num_args = 1..)]
        material_ids: Vec<Uuid>,
        #[arg(long)]
        wake: bool,
    },
    Read {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, conflicts_with = "unread")]
        since: Option<i64>,
        #[arg(long)]
        unread: bool,
        #[arg(long)]
        tail: Option<usize>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        head: bool,
        #[arg(long)]
        after: Option<i64>,
        #[arg(long)]
        before: Option<i64>,
        #[arg(long, env = "WORKSHOP_AGENT_ID", value_name = "NAME|UUID")]
        agent: Option<String>,
        #[arg(long)]
        ack: bool,
    },
}

async fn unread_since(c: &Client, group: Uuid, aid: Uuid) -> Result<i64> {
    let detail = c
        .get(&format!("groups/{group}?turns_limit=0&posts_limit=0"))
        .await?;
    let key = aid.to_string();
    let seq = detail["cursors"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|item| item["agent_id"].as_str() == Some(key.as_str()))
        })
        .and_then(|item| item["last_seq"].as_i64())
        .unwrap_or(0);
    Ok(seq)
}

fn slice_posts(posts: &mut Value, tail: Option<usize>, limit: Option<usize>) {
    let Some(items) = posts["posts"].as_array_mut() else {
        return;
    };
    if let Some(n) = tail {
        let drop_count = items.len().saturating_sub(n);
        items.drain(..drop_count);
    }
    if let Some(n) = limit {
        items.truncate(n);
    }
}

pub async fn execute(c: &Client, b: &Board) -> Result {
    match b {
        Board::Post {
            group,
            body,
            body_file,
            from_material,
            author,
            author_label,
            mentions,
            material_ids,
            wake,
        } => {
            let text = resolve_text_or_material(
                c,
                *group,
                body.as_deref(),
                body_file.as_deref(),
                from_material.as_deref(),
                "body",
            )
            .await?;
            let author_agent_id = resolve_opt_agent(c, *group, author.as_deref()).await?;
            let mut payload = json!({
                "author_agent_id": author_agent_id,
                "body": text,
                "mentions": mentions,
                "material_ids": material_ids,
                "wake": wake,
            });
            if let Some(label) = author_label {
                payload["author_label"] = json!(label);
            }
            c.post(&format!("groups/{group}/posts"), payload).await
        }
        Board::Read {
            group,
            since,
            unread,
            tail,
            limit,
            head,
            after,
            before,
            agent,
            ack,
        } => {
            let aid = resolve_opt_agent(c, *group, agent.as_deref()).await?;
            if *ack && aid.is_none() {
                return Err("missing --agent (or WORKSHOP_AGENT_ID) for --ack".into());
            }
            let since_seq = if let Some(seq) = after {
                *seq
            } else if *unread {
                let agent_id = aid.ok_or("missing --agent (or WORKSHOP_AGENT_ID) for --unread")?;
                unread_since(c, *group, agent_id).await?
            } else {
                since.unwrap_or(0)
            };
            let root = format!("groups/{group}");
            let mut query = format!("since_seq={since_seq}");
            if let Some(seq) = before {
                query.push_str(&format!("&before_seq={seq}"));
            }
            let mut posts = c.get(&format!("{root}/posts?{query}")).await?;
            let tail = if *head { None } else { tail.or(*limit) };
            slice_posts(&mut posts, tail, if *head { *limit } else { None });
            if !*ack {
                return Ok(posts);
            }
            let Some(agent_id) = aid else {
                return Ok(posts);
            };
            let Some(last) = posts["posts"].as_array().and_then(|a| a.last()) else {
                return Ok(posts);
            };
            let path = format!("{root}/agents/{agent_id}/cursor");
            c.post(&path, json!({"last_seq": last["seq"]})).await?;
            Ok(posts)
        }
    }
}
