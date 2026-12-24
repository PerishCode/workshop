use super::*;
pub mod alert;
pub mod charter;
pub mod org;
pub mod page;
pub mod people;
pub mod preferences;
pub mod secretary;
pub mod snapshot;
pub mod timer;
pub use charter::Charter;
pub use page::PageArgs;
pub use secretary::{Secretary, Wake};
#[derive(Subcommand, Serialize)]
#[serde(untagged)]
pub enum Group {
    List {
        #[serde(skip)]
        #[arg(long, conflicts_with = "all")]
        retired: bool,
        #[serde(skip)]
        #[arg(long, conflicts_with = "retired")]
        all: bool,
        #[arg(long, value_name = "NAME|UUID|root")]
        parent: Option<String>,
        #[arg(long)]
        label: Option<String>,
        #[serde(skip)]
        #[command(flatten)]
        page: PageArgs,
    },
    #[command(alias = "spinout")]
    Create {
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true)]
        goal: Option<String>,
        #[serde(skip)]
        #[arg(long = "goal-file", conflicts_with_all = ["goal", "bylaws", "bylaws_file"])]
        goal_file: Option<PathBuf>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true)]
        scope: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true, conflicts_with = "bylaws_file")]
        bylaws: Option<String>,
        #[serde(skip)]
        #[arg(long, conflicts_with = "bylaws")]
        bylaws_file: Option<PathBuf>,
        #[arg(long)]
        leader_name: Option<String>,
        #[arg(long)]
        template: Option<String>,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID")]
        provider: Option<String>,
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
        #[arg(long = "tag", num_args = 1..)]
        tags: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[arg(long = "label")]
        labels: Vec<String>,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long)]
        base_branch: Option<String>,
        #[arg(long)]
        worktree_item: Option<String>,
        #[arg(long)]
        worktree_target: Option<String>,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID")]
        parent: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        prompt: Option<String>,
        #[serde(skip)]
        #[arg(long, conflicts_with = "prompt")]
        prompt_file: Option<PathBuf>,
        #[serde(skip)]
        #[arg(long, conflicts_with_all=["prompt","prompt_file"])]
        from_material: Option<String>,
        #[serde(skip)]
        #[arg(
            long = "fork-from",
            alias = "fork-from-agent-id",
            value_name = "AGENT_ID"
        )]
        fork_from_agent_id: Option<Uuid>,
        #[serde(skip)]
        #[arg(long, conflicts_with = "no_wake")]
        wake: bool,
        #[serde(skip)]
        #[arg(long, conflicts_with = "wake")]
        no_wake: bool,
    },
    #[command(visible_alias = "get")]
    Show {
        #[serde(skip)]
        #[arg(value_name = "ID")]
        target: Option<String>,
        #[serde(skip)]
        #[arg(long, alias = "id", value_name = "ID")]
        group: Option<String>,
        #[serde(skip)]
        #[arg(long)]
        posts_limit: Option<usize>,
        #[serde(skip)]
        #[arg(long)]
        turns_limit: Option<usize>,
        #[serde(skip)]
        #[arg(long)]
        brief: bool,
        #[serde(skip)]
        #[arg(long)]
        include_materials: bool,
        #[serde(skip)]
        #[arg(long)]
        full: bool,
    },
    Prompt {
        #[serde(skip)]
        #[arg(value_name = "ID")]
        target: Option<String>,
        #[serde(skip)]
        #[arg(long, alias = "id", value_name = "ID")]
        group: Option<String>,
        #[serde(skip)]
        #[arg(long, value_enum)]
        role: Option<charter::PromptRole>,
    },
    Update {
        #[serde(skip)]
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true)]
        title: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true)]
        goal: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true)]
        scope: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long, allow_hyphen_values = true, conflicts_with = "bylaws_file")]
        bylaws: Option<String>,
        #[serde(skip)]
        #[arg(long, conflicts_with = "bylaws")]
        bylaws_file: Option<PathBuf>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[arg(long)]
        status: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[arg(long = "label")]
        add_labels: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[arg(long = "unlabel")]
        remove_labels: Vec<String>,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID|none")]
        parent: Option<String>,
    },
    Reorder {
        #[arg(required = true, num_args = 1..)]
        group_ids: Vec<Uuid>,
    },
    Retire {
        #[serde(skip)]
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, allow_hyphen_values = true)]
        reason: Option<String>,
        #[serde(skip)]
        #[arg(long)]
        no_prune_worktrees: bool,
    },
    ReportUp {
        #[serde(skip)]
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Option<Uuid>,
        #[arg(long)]
        kind: String,
        #[arg(long, allow_hyphen_values = true)]
        summary: String,
        #[arg(long, allow_hyphen_values = true)]
        detail: Option<String>,
        #[arg(long, conflicts_with = "no_wake")]
        wake: bool,
        #[arg(long, conflicts_with = "wake")]
        no_wake: bool,
    },
    #[serde(skip)]
    #[command(subcommand)]
    Wake(Wake),
    #[serde(skip)]
    Hint {
        #[command(subcommand)]
        command: Hint,
    },
    #[serde(skip)]
    FeedbackSink {
        #[arg(long, value_name = "NAME|UUID", conflicts_with = "clear")]
        group: Option<String>,
        #[arg(long, conflicts_with = "group")]
        clear: bool,
    },
}
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Cadence {
    #[value(name = "15m")]
    M15,
    #[value(name = "30m")]
    M30,
    #[value(name = "1h")]
    H1,
    #[value(name = "2h")]
    H2,
    #[value(name = "6h")]
    H6,
    #[value(name = "24h")]
    H24,
    #[value(name = "off")]
    Off,
    #[value(name = "until-human", alias = "until_human")]
    UntilHuman,
}
impl Cadence {
    pub(super) fn wire(self) -> &'static str {
        match self {
            Self::M15 => "15m",
            Self::M30 => "30m",
            Self::H1 => "1h",
            Self::H2 => "2h",
            Self::H6 => "6h",
            Self::H24 => "24h",
            Self::Off => "off",
            Self::UntilHuman => "until_human",
        }
    }
}
#[derive(Subcommand)]
pub enum Hint {
    Mute {
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
    },
    Unmute {
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
    },
    Snooze {
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, conflicts_with = "until_human")]
        mins: Option<u32>,
        #[arg(long, conflicts_with = "mins")]
        until_human: bool,
    },
    Cadence {
        #[arg(long, alias = "id", env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(value_enum)]
        cadence: Cadence,
    },
    Config {
        #[arg(long)]
        enabled: Option<bool>,
        #[arg(long, alias = "interval-mins")]
        interval: Option<u32>,
        #[arg(long)]
        condition: Option<String>,
        #[arg(long)]
        max_consecutive: Option<u32>,
        #[arg(long, allow_hyphen_values = true)]
        message: Option<String>,
    },
}
pub async fn execute(c: &Client, g: &Group) -> Result {
    match g {
        Group::List {
            retired,
            all,
            parent,
            label,
            page,
        } => execute_list(c, *retired, *all, parent.as_deref(), label.as_deref(), page).await,
        Group::Show {
            target,
            group,
            posts_limit,
            turns_limit,
            brief,
            include_materials,
            full,
        } => {
            if target.is_some() && group.is_some() {
                return Err("pass either positional <ID> or --group, not both".into());
            }
            let raw = show_target(target, group)?;
            let group = resolve_group(c, &raw).await?;
            let query = show_query(
                *posts_limit,
                *turns_limit,
                *brief,
                *include_materials,
                *full,
            );
            if query.is_empty() {
                c.get(&format!("groups/{group}")).await
            } else {
                c.get(&format!("groups/{group}?{}", query.join("&"))).await
            }
        }
        Group::Prompt {
            target,
            group,
            role,
        } => charter::execute_prompt(c, target, group, *role).await,
        Group::Create { .. } => charter::execute_create(c, g).await,
        Group::Update { .. } => charter::execute_update(c, g).await,
        Group::Reorder { group_ids } => {
            c.post("groups/reorder", json!({"group_ids": group_ids}))
                .await
        }
        Group::Retire {
            group,
            reason,
            no_prune_worktrees,
        } => {
            c.post(
                &format!("groups/{group}/retire"),
                json!({"reason": reason, "prune_clean_worktrees": !no_prune_worktrees}),
            )
            .await
        }
        Group::ReportUp {
            group,
            kind,
            summary,
            detail,
            wake,
            no_wake,
        } => {
            let id = group.ok_or("--group is required")?;
            let wake = if *wake {
                Some(true)
            } else if *no_wake {
                Some(false)
            } else {
                None
            };
            c.post(
                &format!("groups/{id}/report"),
                json!({"kind": kind, "summary": summary, "detail": detail, "wake": wake}),
            )
            .await
        }
        Group::Wake(command) => secretary::execute_wake(c, command).await,
        Group::Hint { command } => secretary::execute_hint(c, command).await,
        Group::FeedbackSink { group, clear } => {
            secretary::execute_feedback_sink(c, group.as_deref(), *clear).await
        }
    }
}
fn show_query(
    posts_limit: Option<usize>,
    turns_limit: Option<usize>,
    brief: bool,
    include_materials: bool,
    full: bool,
) -> Vec<String> {
    let mut query = Vec::new();
    if let Some(n) = posts_limit {
        query.push(format!("posts_limit={n}"));
    }
    if let Some(n) = turns_limit {
        query.push(format!("turns_limit={n}"));
    }
    if brief {
        query.push("brief=true".to_string());
    }
    if include_materials {
        query.push("include_materials=true".to_string());
    }
    if !brief {
        query.push(format!("full={}", full));
    }
    query
}

#[cfg(test)]
mod tests {
    use super::show_query;

    #[test]
    fn show_defaults_to_compact() {
        assert_eq!(show_query(None, None, false, false, false), ["full=false"]);
    }

    #[test]
    fn show_full_requests_expansion() {
        assert_eq!(show_query(None, None, false, false, true), ["full=true"]);
    }
}
async fn execute_list(
    c: &Client,
    retired: bool,
    all: bool,
    parent: Option<&str>,
    label: Option<&str>,
    page: &PageArgs,
) -> Result {
    let status = if retired {
        "retired"
    } else if all {
        "all"
    } else {
        "active"
    };
    let mut params = vec![format!("status={status}")];
    if let Some(raw) = parent {
        let value = match raw {
            "root" => "root".into(),
            _ => resolve_group(c, raw).await?.to_string(),
        };
        params.push(format!("parent_id={value}"));
    }
    if let Some(raw) = label {
        params.push(format!("label={raw}"));
    }
    c.get(&page.path("groups", params)).await
}
fn show_target(target: &Option<String>, group: &Option<String>) -> Result<String> {
    let env_id = || {
        env::var("WORKSHOP_GROUP_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
    };
    target
        .clone()
        .or_else(|| group.clone())
        .or_else(env_id)
        .ok_or_else(|| "missing group id (pass <ID>, --group, or set WORKSHOP_GROUP_ID)".into())
}
pub async fn resolve_group(c: &Client, value: &str) -> Result<Uuid> {
    let trimmed = value.trim();
    if let Ok(id) = trimmed.parse::<Uuid>() {
        return Ok(id);
    }
    let res = c.get("groups?status=active").await?;
    let groups = res["groups"]
        .as_array()
        .ok_or("missing groups list in response")?;
    let exact: Vec<Uuid> = groups
        .iter()
        .filter(|g| g["title"].as_str() == Some(trimmed))
        .filter_map(|g| g["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0]);
    }
    if exact.len() > 1 {
        return Err(format!("ambiguous group title: {trimmed}").into());
    }
    let matches: Vec<Uuid> = groups
        .iter()
        .filter(|g| {
            g["title"]
                .as_str()
                .is_some_and(|t| t.eq_ignore_ascii_case(trimmed))
        })
        .filter_map(|g| g["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    match matches.as_slice() {
        [id] => Ok(*id),
        [] => Err(format!("group not found: {trimmed}").into()),
        _ => Err(format!("ambiguous group title: {trimmed}").into()),
    }
}
