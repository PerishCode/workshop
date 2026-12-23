use super::*;

#[derive(Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lane {
    Backlog,
    Ready,
    InProgress,
    InReview,
    Done,
}

impl Lane {
    fn slug(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Ready => "ready",
            Self::InProgress => "in_progress",
            Self::InReview => "in_review",
            Self::Done => "done",
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    P0,
    P1,
    P2,
}

#[derive(Subcommand)]
pub enum Item {
    List {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, value_enum)]
        lane: Option<Lane>,
        #[arg(long)]
        repo: Option<String>,
        #[command(flatten)]
        page: group::PageArgs,
    },
    #[command(visible_alias = "get")]
    Show {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", value_name = "ID|KEY")]
        item: String,
    },
    Create {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long, conflicts_with = "summary_file")]
        summary: Option<String>,
        #[arg(long, value_name = "PATH")]
        summary_file: Option<PathBuf>,
        #[arg(long, value_enum)]
        lane: Option<Lane>,
        #[arg(long, value_enum)]
        priority: Option<Priority>,
        #[arg(long)]
        wave: Option<String>,
        #[arg(long, alias = "external-ref")]
        external: Option<String>,
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long)]
        base_branch: Option<String>,
        #[arg(long, alias = "assignee-agent-id", value_name = "NAME|UUID")]
        assignee: Option<String>,
    },
    Update {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", value_name = "ID|KEY")]
        item: String,
        #[arg(long, allow_hyphen_values = true)]
        title: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        summary: Option<String>,
        #[arg(long, value_enum)]
        lane: Option<Lane>,
        #[arg(long, value_enum)]
        priority: Option<Priority>,
        #[arg(long)]
        wave: Option<String>,
        #[arg(long, alias = "external-ref")]
        external: Option<String>,
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long)]
        base_branch: Option<String>,
        #[arg(long, alias = "checkout-id")]
        checkout: Option<Uuid>,
        #[arg(long, alias = "assignee-agent-id", value_name = "NAME|UUID")]
        assignee: Option<String>,
    },
    Delete {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", value_name = "ID|KEY")]
        item: String,
    },
    Verify {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", value_name = "ID|KEY")]
        item: String,
        #[arg(long)]
        command: String,
        #[arg(long, num_args = 0..=1, default_missing_value = "true", value_parser = clap::value_parser!(bool))]
        passed: bool,
        #[arg(long)]
        head_sha: Option<String>,
        #[arg(long, alias = "material-id")]
        material: Option<Uuid>,
        #[arg(long)]
        actor: Option<String>,
    },
    Integrate {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", value_name = "ID|KEY")]
        item: String,
        #[arg(long)]
        target_branch: String,
        #[arg(long)]
        merge_sha: String,
        #[arg(long)]
        push: bool,
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long, default_value = "origin")]
        remote: String,
    },
}

pub async fn resolve_item(c: &Client, group: Uuid, value: &str) -> Result<Uuid> {
    let trimmed = value.trim();
    if let Ok(id) = trimmed.parse::<Uuid>() {
        return Ok(id);
    }
    let detail = c.get(&format!("groups/{group}/project")).await?;
    let items = detail["items"]
        .as_array()
        .ok_or("missing items list in project response")?;
    let found = items
        .iter()
        .find(|it| {
            it["key"]
                .as_str()
                .is_some_and(|k| k.eq_ignore_ascii_case(trimmed))
        })
        .and_then(|it| it["id"].as_str())
        .and_then(|s| s.parse::<Uuid>().ok())
        .ok_or_else(|| format!("item not found in group {group}: {trimmed}"))?;
    Ok(found)
}

fn repo_matches(repo: &str, needle: &str, project_repos: &[Value]) -> bool {
    if repo == needle || repo.ends_with(&format!("/{needle}")) {
        return true;
    }
    project_repos.iter().any(|r| {
        r["alias"]
            .as_str()
            .is_some_and(|a| a.eq_ignore_ascii_case(needle))
            && r["repo_root"].as_str() == Some(repo)
    })
}

fn filter_items(items: &mut Value, repos: &[Value], lane: Option<Lane>, repo: Option<&str>) {
    let Some(arr) = items.as_array_mut() else {
        return;
    };
    if let Some(l) = lane {
        arr.retain(|it| it["lane"].as_str() == Some(l.slug()));
    }
    if let Some(r) = repo {
        arr.retain(|it| {
            it["repo_root"]
                .as_str()
                .is_some_and(|p| repo_matches(p, r, repos))
        });
    }
}

async fn assignee_value(c: &Client, group: Uuid, raw: &str) -> Result<Value> {
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    Ok(json!(resolve_agent(c, group, raw).await?))
}

fn find_item(items: &Value, id: Uuid, raw: &str) -> Result<Value> {
    let key = id.to_string();
    items
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|it| it["id"].as_str() == Some(key.as_str()))
        })
        .cloned()
        .ok_or_else(|| format!("item not found: {raw}").into())
}

pub async fn execute_item(c: &Client, i: &Item) -> Result {
    match i {
        Item::List {
            group,
            lane,
            repo,
            page,
        } => {
            let mut params = Vec::new();
            if let Some(l) = lane {
                params.push(format!("lane={}", l.slug()));
            }
            if let Some(r) = repo.as_deref() {
                params.push(format!("repo={r}"));
            }
            let url = page.path(&format!("groups/{group}/items"), params);
            let mut reply = c.get(&url).await?;
            if let Some(arr) = reply.get_mut("items") {
                filter_items(arr, &[], *lane, None);
            }
            Ok(reply)
        }
        Item::Show { group, item } => {
            let iid = resolve_item(c, *group, item).await?;
            let detail = c.get(&format!("groups/{group}/project")).await?;
            Ok(json!({"item": find_item(&detail["items"], iid, item)?}))
        }
        Item::Create {
            group,
            title,
            summary,
            summary_file,
            lane,
            priority,
            wave,
            external,
            repo_root,
            base_branch,
            assignee,
        } => {
            let text = if summary.is_some() || summary_file.is_some() {
                read_text(summary.as_deref(), summary_file.as_deref(), "summary")?
            } else {
                String::new()
            };
            let assignee_agent_id = resolve_opt_agent(c, *group, assignee.as_deref()).await?;
            let body = json!({
                "title": title,
                "summary": text,
                "lane": lane.unwrap_or(Lane::Backlog),
                "priority": priority.unwrap_or(Priority::P1),
                "wave": wave,
                "external_ref": external,
                "repo_root": repo_root,
                "base_branch": base_branch,
                "assignee_agent_id": assignee_agent_id,
            });
            c.post(&format!("groups/{group}/items"), body).await
        }
        Item::Update {
            group,
            item,
            title,
            summary,
            lane,
            priority,
            wave,
            external,
            repo_root,
            base_branch,
            checkout,
            assignee,
        } => {
            let iid = resolve_item(c, *group, item).await?;
            let mut body = serde_json::Map::new();
            if let Some(v) = title {
                body.insert("title".into(), json!(v));
            }
            if let Some(v) = summary {
                body.insert("summary".into(), json!(v));
            }
            if let Some(v) = lane {
                body.insert("lane".into(), json!(v));
            }
            if let Some(v) = priority {
                body.insert("priority".into(), json!(v));
            }
            if let Some(v) = wave {
                body.insert("wave".into(), json!(v));
            }
            if let Some(v) = external {
                body.insert("external_ref".into(), json!(v));
            }
            if let Some(v) = repo_root {
                body.insert("repo_root".into(), json!(v));
            }
            if let Some(v) = base_branch {
                body.insert("base_branch".into(), json!(v));
            }
            if let Some(v) = checkout {
                body.insert("checkout_id".into(), json!(v));
            }
            if let Some(v) = assignee.as_deref() {
                let val = assignee_value(c, *group, v).await?;
                body.insert("assignee_agent_id".into(), val);
            }
            c.patch(&format!("groups/{group}/items/{iid}"), Value::Object(body))
                .await
        }
        Item::Delete { group, item } => {
            let iid = resolve_item(c, *group, item).await?;
            c.delete(&format!("groups/{group}/items/{iid}")).await
        }
        Item::Verify {
            group,
            item,
            command,
            passed,
            head_sha,
            material,
            actor,
        } => {
            let iid = resolve_item(c, *group, item).await?;
            let body = json!({
                "command": command,
                "passed": passed,
                "head_sha": head_sha,
                "material_id": material,
                "actor": actor,
            });
            c.post(&format!("groups/{group}/items/{iid}/verify"), body)
                .await
        }
        Item::Integrate {
            group,
            item,
            target_branch,
            merge_sha,
            push,
            repo_root,
            remote,
        } => {
            let iid = resolve_item(c, *group, item).await?;
            let root = repo_root.as_ref().map(|p| p.canonicalize()).transpose()?;
            let body = json!({
                "target_branch": target_branch,
                "merge_sha": merge_sha,
                "push": push,
                "repo_root": root,
                "remote": remote,
            });
            c.post(&format!("groups/{group}/items/{iid}/integrate"), body)
                .await
        }
    }
}
