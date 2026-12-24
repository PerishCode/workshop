use super::*;
use client::Client;
use serde::Serialize;
use std::io::Read;

pub mod agent;
pub mod board;
pub mod bridge;
pub use bridge::browser;
pub use bridge::gui;
pub mod channel;
pub mod group;
pub mod material;
pub mod preset;
pub mod project;
pub mod task;
pub(crate) struct StoppedCandidate {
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
pub(crate) fn finished(agent: &Value, tasks: &[Value]) -> bool {
    let tags = agent["tags"].as_array().cloned().unwrap_or_default();
    let standing = tags.iter().any(|tag| {
        tag.as_str().is_some_and(|tag| {
            tag.starts_with("secretary:") || ["persistent", "standing"].contains(&tag)
        })
    });
    let worker = tags.iter().any(|tag| tag.as_str() == Some("system:worker"));
    let leader = tags.iter().any(|tag| tag.as_str() == Some("system:leader"));
    if !worker
        || leader
        || standing
        || matches!(agent["turn_state"].as_str(), Some("started" | "streaming"))
    {
        return false;
    }
    let id = agent["id"].as_str().unwrap_or_default();
    let assigned = tasks
        .iter()
        .filter(|task| task["assignee_agent_id"].as_str() == Some(id));
    let statuses: Vec<_> = assigned.map(|task| task["status"].as_str()).collect();
    !statuses.is_empty()
        && statuses
            .iter()
            .all(|status| matches!(status, Some("settled" | "cancelled")))
}
pub(crate) fn collect_candidates(
    group_id: &str,
    group_title: &str,
    agents: &[Value],
    tasks: &[Value],
    out: &mut Vec<StoppedCandidate>,
) {
    for a in agents {
        if !a["retired_at"].is_null() || !a["active_lease"].is_null() || finished(a, tasks) {
            continue;
        }
        let Some(agent_id) = a["id"].as_str() else {
            continue;
        };
        out.push(StoppedCandidate {
            group_id: group_id.into(),
            group_title: group_title.into(),
            agent_id: agent_id.into(),
            name: a["name"].as_str().unwrap_or_default().into(),
            turn_state: a["turn_state"].clone(),
        });
    }
}

pub use agent::Agent;
pub use board::{Board, Interact, Report, Signal};
pub use browser::Browser;
pub use channel::Channel;
pub use group::{Charter, Group, Secretary};
pub use material::Material;
pub use preset::provider;
pub use preset::provider::Provider;
pub use preset::template::Template;
pub use project::{Checkout, Item, Project};
pub use task::Task;

#[derive(Subcommand)]
pub enum Harness {
    List,
    Check,
}

fn match_agent(agents: &[&Value], trimmed: &str) -> std::result::Result<Option<Uuid>, String> {
    let exact: Vec<Uuid> = agents
        .iter()
        .filter(|item| item["name"].as_str() == Some(trimmed))
        .filter_map(|item| item["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    if exact.len() == 1 {
        return Ok(Some(exact[0]));
    }
    if exact.len() > 1 {
        return Err(format!("ambiguous agent name: {trimmed}"));
    }
    let matches: Vec<Uuid> = agents
        .iter()
        .filter(|item| {
            item["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(trimmed))
        })
        .filter_map(|item| item["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    match matches.as_slice() {
        [id] => Ok(Some(*id)),
        [] => Ok(None),
        _ => Err(format!("ambiguous agent name: {trimmed}")),
    }
}

pub async fn resolve_agent(c: &Client, group: Uuid, value: &str) -> Result<Uuid> {
    let trimmed = value.trim();
    if let Ok(id) = trimmed.parse::<Uuid>() {
        return Ok(id);
    }
    let detail = c
        .get(&format!(
            "groups/{group}?turns_limit=0&posts_limit=0&include_retired=true"
        ))
        .await?;
    let agents = detail["agents"]
        .as_array()
        .ok_or("missing agents list in group response")?;
    let active: Vec<&Value> = agents
        .iter()
        .filter(|item| item["retired_at"].is_null())
        .collect();
    if let Some(id) = match_agent(&active, trimmed)? {
        return Ok(id);
    }
    let retired: Vec<&Value> = agents
        .iter()
        .filter(|item| !item["retired_at"].is_null())
        .collect();
    if let Some(id) = match_agent(&retired, trimmed)? {
        return Ok(id);
    }
    Err(format!("agent not found in group {group}: {trimmed}").into())
}

pub async fn resolve_opt_agent(
    c: &Client,
    group: Uuid,
    value: Option<&str>,
) -> Result<Option<Uuid>> {
    match value {
        Some(v) => Ok(Some(resolve_agent(c, group, v).await?)),
        None => Ok(None),
    }
}

pub async fn resolve_text_or_material(
    c: &Client,
    group: Uuid,
    inline: Option<&str>,
    file: Option<&Path>,
    material: Option<&str>,
    label: &str,
) -> Result<String> {
    if let Some(key) = material {
        if inline.is_some() || file.is_some() {
            return Err("choose a single text source".into());
        }
        let raw = material::show_material(c, group, key, None, true).await?;
        return Ok(raw.as_str().ok_or("missing material content")?.into());
    }
    read_text(inline, file, label)
}

pub fn read_text(inline: Option<&str>, file: Option<&Path>, label: &str) -> Result<String> {
    if let Some(text) = inline {
        return Ok(text.to_string());
    }
    if let Some(path) = file {
        if path == Path::new("-") {
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            return Ok(buf);
        }
        return Ok(fs::read_to_string(path)?);
    }
    Err(format!("missing {label}").into())
}

pub async fn execute(c: &Client, cmd: &Action) -> Result {
    match cmd {
        Action::Harness(_) => c.get("harnesses").await,
        Action::Provider(p) => preset::provider::execute(c, p).await,
        Action::Template(t) => preset::template::execute(c, t).await,
        Action::Group(g) => group::execute(c, g).await,
        Action::People(p) => group::people::execute(c, p).await,
        Action::Alert(a) => group::alert::execute(c, a).await,
        Action::Charter(cmd) => group::charter::execute_charter(c, cmd).await,
        Action::Secretary(s) => group::secretary::execute(c, s).await,
        Action::Agent(a) => agent::execute(c, a).await,
        Action::Board(b) => board::execute(c, b).await,
        Action::Report(r) => board::execute_report(c, r).await,
        Action::Interact(i) => board::interact::execute(c, i).await,
        Action::Signal(s) => board::execute_signal(c, s).await,
        Action::Browser { command, .. } => browser::execute(c, command).await,
        Action::Gui {
            platform,
            session,
            command,
        } => gui::execute(c, command, platform.clone(), session.clone()).await,
        Action::Channel(ch) => channel::execute(c, ch).await,
        Action::Material(m) => material::execute(c, m).await,
        Action::Task(t) => task::execute(c, t).await,
        Action::Project(p) => project::execute_project(c, p).await,
        Action::Scout(s) => project::scout::execute(c, s).await,
        Action::Item(i) => project::execute_item(c, i).await,
        Action::Checkout(ch) => project::execute_checkout(c, ch).await,
        Action::Dashboard {
            group,
            window,
            global,
        } => {
            let mut query = Vec::new();
            if let Some(id) = if *global { None } else { *group } {
                query.push(format!("group_id={id}"));
            }
            if let Some(window) = window {
                query.push(format!("window={}", window.as_str()));
            }
            if query.is_empty() {
                c.get("dashboard").await
            } else {
                c.get(&format!("dashboard?{}", query.join("&"))).await
            }
        }
        Action::Quota { refresh: true, .. } => c.post("quota/refresh", json!({})).await,
        Action::Quota {
            history: true,
            limit,
            since,
            ..
        } => {
            let mut path = format!("quota/snapshots?limit={limit}");
            if let Some(since) = since {
                path.push_str(&format!("&since={}", since.replace('+', "%2B")));
            }
            c.get(&path).await
        }
        Action::Quota {
            refresh: false,
            history: false,
            ..
        } => c.get("quota").await,
        Action::Telemetry {
            window,
            surface,
            group,
        } => {
            let mut query = vec![format!("window={}", window.as_str())];
            if let Some(value) = surface {
                query.push(format!("surface={value}"));
            }
            if let Some(value) = group {
                query.push(format!("group_id={value}"));
            }
            c.get(&format!("telemetry/summary?{}", query.join("&")))
                .await
        }
        Action::Preferences(p) => group::preferences::execute(c, p).await,
        Action::Timer(t) => group::timer::execute(c, t).await,
        _ => Err("unsupported command".into()),
    }
}
