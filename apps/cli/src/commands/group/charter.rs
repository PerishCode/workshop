use super::*;

#[derive(Subcommand)]
pub enum Charter {
    Show,
    Set {
        #[arg(long, allow_hyphen_values = true, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long, conflicts_with = "body")]
        body_file: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum PromptRole {
    Leader,
    Worker,
}

impl PromptRole {
    fn wire(self) -> &'static str {
        match self {
            Self::Leader => "leader",
            Self::Worker => "worker",
        }
    }
}

pub async fn execute_charter(c: &Client, cmd: &Charter) -> Result {
    match cmd {
        Charter::Show => c.get("charter").await,
        Charter::Set { body, body_file } => {
            let body = read_text(
                body.as_deref(),
                body_file.as_deref(),
                "--body or --body-file",
            )?;
            c.patch("charter", json!({"body": body})).await
        }
    }
}

pub async fn execute_create(c: &Client, g: &Group) -> Result {
    let Group::Create {
        provider,
        parent,
        bylaws_file,
        goal_file,
        prompt_file,
        from_material,
        fork_from_agent_id,
        wake,
        no_wake,
        ..
    } = g
    else {
        return Err("expected group create".into());
    };
    let mut body = json!(g);
    if let Some(agent_id) = fork_from_agent_id {
        body["fork_from_agent_id"] = json!(agent_id);
    }
    if *wake {
        body["wake"] = json!(true);
    } else if *no_wake {
        body["wake"] = json!(false);
    }
    if let Some(raw) = provider.as_deref() {
        body["provider_id"] = json!(provider::resolve_provider(c, raw).await?);
    }
    if let Some(raw) = parent.as_deref() {
        body["parent_group_id"] = json!(resolve_group(c, raw).await?);
    }
    if let Some(path) = bylaws_file {
        body["bylaws"] = json!(fs::read_to_string(path)?);
    }
    if let Some(path) = goal_file {
        body["goal"] = json!(fs::read_to_string(path)?);
    }
    if let Some(key) = from_material {
        let group = env::var("WORKSHOP_GROUP_ID")
            .ok()
            .or_else(|| parent.clone())
            .ok_or("missing material source group")?;
        let id = resolve_group(c, &group).await?;
        body["prompt"] =
            json!(resolve_text_or_material(c, id, None, None, Some(key), "prompt").await?);
    }
    if let Some(path) = prompt_file {
        body["prompt"] = json!(fs::read_to_string(path)?);
    }
    c.post("groups", body).await
}

pub async fn execute_update(c: &Client, g: &Group) -> Result {
    let Group::Update {
        group,
        parent,
        bylaws_file,
        ..
    } = g
    else {
        return Err("expected group update".into());
    };
    let mut body = json!(g);
    if let Some(raw) = parent.as_deref() {
        body["parent_group_id"] = if raw == "none" {
            Value::Null
        } else {
            json!(resolve_group(c, raw).await?)
        };
    }
    if let Some(path) = bylaws_file {
        body["bylaws"] = json!(fs::read_to_string(path)?);
    }
    c.patch(&format!("groups/{group}"), body).await
}

pub async fn execute_prompt(
    c: &Client,
    target: &Option<String>,
    group: &Option<String>,
    role: Option<PromptRole>,
) -> Result {
    if target.is_some() && group.is_some() {
        return Err("pass either positional <ID> or --group, not both".into());
    }
    let raw = super::show_target(target, group)?;
    let id = super::resolve_group(c, &raw).await?;
    let path = match role {
        Some(role) => format!("groups/{id}/prompt?role={}", role.wire()),
        None => format!("groups/{id}/prompt"),
    };
    let mut response = c.get(&path).await?;
    if let Some(role) = role {
        let key = role.wire();
        if response.get("prompt").is_none() {
            if let Some(prompt) = response.get("prompts").and_then(|v| v.get(key)).cloned() {
                response["role"] = json!(key);
                response["prompt"] = prompt;
            }
        }
    }
    Ok(response)
}
