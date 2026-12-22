use super::*;

#[derive(Args, Serialize)]
pub struct Target {
    #[serde(skip)]
    #[arg(long, env = "WORKSHOP_GROUP_ID")]
    pub group: Uuid,
    #[serde(skip)]
    #[arg(long, value_name = "NAME|UUID")]
    pub agent: String,
}

#[derive(Subcommand, Serialize)]
#[serde(untagged)]
pub enum Agent {
    List {
        #[serde(skip)]
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[serde(skip)]
        #[arg(long, conflicts_with = "retired")]
        all: bool,
        #[serde(skip)]
        #[arg(long, conflicts_with = "all")]
        retired: bool,
        #[serde(skip)]
        #[arg(long)]
        brief: bool,
    },
    Spawn {
        #[serde(skip)]
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long)]
        template: Option<String>,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID")]
        provider: Option<String>,
        #[arg(long)]
        name: String,
        #[arg(long = "tag", num_args = 1..)]
        tags: Vec<String>,
        #[arg(long)]
        harness: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        tier_reason: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        #[arg(long, alias = "primer")]
        context: Option<String>,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long)]
        base_branch: Option<String>,
        #[arg(long)]
        worktree: bool,
        #[arg(long, alias = "worktree-branch")]
        branch: Option<String>,
        #[arg(long)]
        worktree_item: Option<String>,
        #[arg(long)]
        worktree_target: Option<String>,
        #[serde(skip)]
        #[arg(long, alias = "item-id", value_name = "ID|KEY")]
        item: Option<String>,
        #[serde(skip)]
        #[arg(long, alias = "checkout-id")]
        checkout: Option<Uuid>,
        #[arg(long, value_enum, ignore_case = true)]
        #[serde(skip_serializing_if = "Option::is_none")]
        task_kind: Option<task::Taskkind>,
    },
    Tag {
        #[command(flatten)]
        #[serde(skip)]
        target: Target,
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
    Rename {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, env = "WORKSHOP_AGENT_ID")]
        agent: Option<String>,
        #[arg(long)]
        name: String,
    },
    Prompt {
        #[command(flatten)]
        #[serde(skip)]
        target: Target,
        #[arg(long, allow_hyphen_values = true)]
        text: String,
        #[arg(long)]
        steer: bool,
    },
    Cancel(Target),
    Rebind {
        #[command(flatten)]
        #[serde(skip)]
        target: Target,
        #[arg(long)]
        template: Option<String>,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID", conflicts_with = "clear_provider")]
        provider: Option<String>,
        #[serde(skip)]
        #[arg(long)]
        clear_provider: bool,
        #[arg(long)]
        harness: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        #[arg(long, alias = "primer")]
        context: Option<String>,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long)]
        resume: bool,
    },
    Stop {
        #[command(flatten)]
        #[serde(skip)]
        target: Target,
        #[arg(long)]
        retire: bool,
        #[arg(long, allow_hyphen_values = true)]
        reason: Option<String>,
    },
    Retire {
        #[command(flatten)]
        #[serde(skip)]
        target: Target,
        #[arg(long, allow_hyphen_values = true)]
        reason: Option<String>,
    },
    History {
        #[command(flatten)]
        #[serde(skip)]
        target: Target,
        #[serde(skip)]
        #[arg(long)]
        limit: Option<usize>,
    },
    ResumeStopped {
        #[serde(skip)]
        #[arg(long)]
        group: Option<Uuid>,
        #[serde(skip)]
        #[arg(long)]
        dry_run: bool,
    },
}

struct StoppedCandidate {
    group_id: String,
    group_title: String,
    agent_id: String,
    name: String,
    turn_state: Value,
}

impl StoppedCandidate {
    fn to_json(&self) -> Value {
        json!({
            "group_id": self.group_id,
            "group_title": self.group_title,
            "agent_id": self.agent_id,
            "name": self.name,
            "turn_state": self.turn_state,
        })
    }
}

fn collect_candidates(
    group_id: &str,
    group_title: &str,
    agents: &[Value],
    out: &mut Vec<StoppedCandidate>,
) {
    for a in agents {
        if !a["retired_at"].is_null() || !a["active_lease"].is_null() {
            continue;
        }
        let Some(agent_id) = a["id"].as_str() else {
            continue;
        };
        out.push(StoppedCandidate {
            group_id: group_id.to_string(),
            group_title: group_title.to_string(),
            agent_id: agent_id.to_string(),
            name: a["name"].as_str().unwrap_or_default().to_string(),
            turn_state: a["turn_state"].clone(),
        });
    }
}

async fn gather_candidates(c: &Client, group: Option<Uuid>) -> Result<Vec<StoppedCandidate>> {
    let mut candidates = Vec::new();
    if let Some(gid) = group {
        let detail = c
            .get(&format!("groups/{gid}?turns_limit=0&posts_limit=0"))
            .await?;
        let status = detail["group"]["status"].as_str().unwrap_or_default();
        if status != "active" || !detail["group"]["retired_at"].is_null() {
            return Err(format!("group {gid} is not active").into());
        }
        let gid_str = detail["group"]["id"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| gid.to_string());
        let title = detail["group"]["title"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let agents = detail["agents"]
            .as_array()
            .ok_or("missing agents list in group response")?;
        collect_candidates(&gid_str, &title, agents, &mut candidates);
        return Ok(candidates);
    }
    let list = c.get("groups").await?;
    let groups = list["groups"]
        .as_array()
        .ok_or("missing groups list in response")?;
    for g in groups {
        if g["status"].as_str() != Some("active") || !g["retired_at"].is_null() {
            continue;
        }
        let Some(gid) = g["id"].as_str() else {
            continue;
        };
        let title = g["title"].as_str().unwrap_or_default();
        let resp = c.get(&format!("groups/{gid}/agents?status=active")).await?;
        let agents = resp["agents"]
            .as_array()
            .ok_or("missing agents list in response")?;
        collect_candidates(gid, title, agents, &mut candidates);
    }
    Ok(candidates)
}

async fn resume_stopped(c: &Client, group: Option<Uuid>, dry_run: bool) -> Result {
    let candidates = gather_candidates(c, group).await?;
    if dry_run {
        let items: Vec<Value> = candidates.iter().map(StoppedCandidate::to_json).collect();
        return Ok(json!({
            "dry_run": true,
            "candidates": items,
            "total": items.len(),
        }));
    }
    let mut results = Vec::with_capacity(candidates.len());
    let mut resumed = 0usize;
    let mut failed = 0usize;
    for item in &candidates {
        let path = format!("groups/{}/agents/{}/rebind", item.group_id, item.agent_id);
        let (ok, error) = match c.post(&path, json!({"resume": true})).await {
            Ok(_) => {
                resumed += 1;
                (true, None)
            }
            Err(err) => {
                failed += 1;
                (false, Some(err.to_string()))
            }
        };
        results.push(json!({
            "group_id": item.group_id,
            "group_title": item.group_title,
            "agent_id": item.agent_id,
            "name": item.name,
            "ok": ok,
            "error": error,
        }));
    }
    Ok(json!({
        "dry_run": false,
        "total": candidates.len(),
        "resumed": resumed,
        "failed": failed,
        "results": results,
    }))
}

async fn history(c: &Client, target: &Target, limit: Option<usize>) -> Result {
    let aid = resolve_agent(c, target.group, &target.agent).await?;
    let detail = c
        .get(&format!(
            "groups/{}?turns_limit=0&posts_limit=0",
            target.group
        ))
        .await?;
    let key = aid.to_string();
    let agent = detail["agents"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|a| a["id"].as_str() == Some(key.as_str()))
        })
        .cloned()
        .ok_or_else(|| {
            format!(
                "agent not found in group {}: {}",
                target.group, target.agent
            )
        })?;
    let leases: Vec<Value> = detail["leases"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|l| l["agent_id"].as_str() == Some(key.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let lim = limit.unwrap_or(50).clamp(1, 100);
    let turns = c
        .get(&format!(
            "groups/{}/turns?agent_id={aid}&limit={lim}",
            target.group
        ))
        .await?;
    Ok(json!({
        "agent": agent,
        "leases": leases,
        "turns": turns["turns"],
        "has_older": turns["has_older"],
        "has_newer": turns["has_newer"],
        "oldest_cursor": turns["oldest_cursor"],
        "newest_cursor": turns["newest_cursor"],
    }))
}

fn strip_context(item: &mut Value) {
    if let Some(map) = item.as_object_mut() {
        map.remove("context");
    }
}

fn strip_agent_context(reply: &mut Value) {
    if let Some(items) = reply["agents"].as_array_mut() {
        items.iter_mut().for_each(strip_context);
    }
}

pub async fn execute(c: &Client, a: &Agent) -> Result {
    let (t, action) = match a {
        Agent::List {
            group,
            all,
            retired,
            brief,
        } => {
            let status = if *all {
                "all"
            } else if *retired {
                "retired"
            } else {
                "active"
            };
            let mut reply = c
                .get(&format!("groups/{group}/agents?status={status}"))
                .await?;
            if *brief {
                strip_agent_context(&mut reply);
            }
            return Ok(reply);
        }
        Agent::Spawn {
            group,
            provider,
            repo_root,
            item,
            checkout,
            ..
        } => {
            let mut body = json!(a);
            if let Some(p) = repo_root
                && let Ok(canon) = p.canonicalize()
            {
                body["repo_root"] = json!(canon);
            }
            if let Some(raw) = provider.as_deref() {
                body["provider_id"] = json!(provider::resolve_provider(c, raw).await?);
            }
            if let Some(raw) = item.as_deref() {
                body["item_id"] = json!(project::resolve_item(c, *group, raw).await?);
            }
            if let Some(cid) = checkout {
                body["checkout_id"] = json!(cid);
            }
            return c.post(&format!("groups/{group}/agents"), body).await;
        }
        Agent::Tag { target, .. } => {
            let aid = resolve_agent(c, target.group, &target.agent).await?;
            let path = format!("groups/{}/agents/{aid}/tags", target.group);
            return c.patch(&path, json!(a)).await;
        }
        Agent::Rename { group, agent, name } => {
            let raw = agent
                .as_deref()
                .ok_or("missing --agent or WORKSHOP_AGENT_ID")?;
            let aid = resolve_agent(c, *group, raw).await?;
            let path = format!("groups/{group}/agents/{aid}");
            return c.patch(&path, json!({"name": name})).await;
        }
        Agent::History { target, limit } => return history(c, target, *limit).await,
        Agent::ResumeStopped { group, dry_run } => {
            return resume_stopped(c, *group, *dry_run).await;
        }
        Agent::Rebind {
            target,
            provider,
            clear_provider,
            ..
        } => {
            let mut body = json!(a);
            if *clear_provider {
                body["clear_provider"] = json!(true);
                body["provider_id"] = Value::Null;
            } else if let Some(raw) = provider.as_deref() {
                body["provider_id"] = json!(provider::resolve_provider(c, raw).await?);
            }
            let aid = resolve_agent(c, target.group, &target.agent).await?;
            let path = format!("groups/{}/agents/{aid}/rebind", target.group);
            return c.post(&path, body).await;
        }
        Agent::Prompt { target, .. } => (target, "prompt"),
        Agent::Cancel(t) => (t, "cancel"),
        Agent::Stop { target, .. } => (target, "stop"),
        Agent::Retire { target, .. } => (target, "retire"),
    };
    let aid = resolve_agent(c, t.group, &t.agent).await?;
    let path = format!("groups/{}/agents/{aid}/{action}", t.group);
    c.post(&path, json!(a)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_stopped_flags() {
        let parsed = Cli::try_parse_from(["workshop", "agent", "resume-stopped"]).unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Agent(Agent::ResumeStopped {
                group: None,
                dry_run: false,
            })
        ));

        let id = "00000000-0000-0000-0000-000000000001";
        let parsed = Cli::try_parse_from([
            "workshop",
            "agent",
            "resume-stopped",
            "--group",
            id,
            "--dry-run",
        ])
        .unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Agent(Agent::ResumeStopped {
                group: Some(gid),
                dry_run: true,
            }) if gid == id.parse::<Uuid>().unwrap()
        ));
    }
}
