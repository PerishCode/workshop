use super::super::{Client, Result, read_text, resolve_agent, resolve_opt_agent};
use super::resolve_item;
use clap::{Args, ValueEnum};
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command};
use uuid::Uuid;
use workshop_workspace as ws;

#[derive(Clone, Copy, ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Dispatchkind {
    Implement,
    Verify,
    Repair,
    Decide,
    Investigate,
}

#[derive(Args)]
pub struct Dispatch {
    #[arg(long, env = "WORKSHOP_GROUP_ID")]
    pub group: Uuid,
    #[arg(long)]
    pub name: String,
    #[arg(long)]
    pub template: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub tier_reason: Option<String>,
    #[arg(long, required_unless_present = "no_worktree")]
    pub branch: Option<String>,
    #[arg(long)]
    pub title: String,
    #[arg(long, alias = "item-id", value_name = "KEY|UUID")]
    pub item: Option<String>,
    #[arg(long)]
    pub repo_root: Option<PathBuf>,
    #[arg(long)]
    pub base_branch: Option<String>,
    #[arg(long, value_enum, default_value_t = Dispatchkind::Implement)]
    pub kind: Dispatchkind,
    #[arg(long = "tag", num_args = 1..)]
    pub tags: Vec<String>,
    #[arg(long = "step", num_args = 1.., value_name = "LABEL")]
    pub steps: Vec<String>,
    #[arg(long, conflicts_with = "summary_file")]
    pub summary: Option<String>,
    #[arg(long, value_name = "PATH")]
    pub summary_file: Option<PathBuf>,
    #[arg(long, conflicts_with = "brief_file")]
    pub brief: Option<String>,
    #[arg(long, value_name = "PATH")]
    pub brief_file: Option<PathBuf>,
    #[arg(long)]
    pub no_worktree: bool,
    #[arg(long)]
    pub no_wake: bool,
}

#[derive(Args)]
pub struct Settle {
    #[arg(long, env = "WORKSHOP_GROUP_ID")]
    pub group: Uuid,
    #[arg(long)]
    pub task: Uuid,
    #[arg(long)]
    pub verdict: Option<String>,
    #[arg(long, alias = "id", value_name = "KEY|UUID")]
    pub item: Option<String>,
    #[arg(long)]
    pub verify_cmd: Option<String>,
    #[arg(long, value_name = "AGENT")]
    pub retire: Option<String>,
    #[arg(long)]
    pub retire_reason: Option<String>,
    #[arg(long, value_name = "PATH")]
    pub remove_worktree: Option<PathBuf>,
    #[arg(long)]
    pub push: bool,
    #[arg(long)]
    pub repo_root: Option<PathBuf>,
    #[arg(long)]
    pub branch: Option<String>,
    #[arg(long, default_value = "origin")]
    pub remote: String,
}

async fn find_item(c: &Client, group: Uuid, raw: &str) -> Result<(Uuid, Value)> {
    let iid = resolve_item(c, group, raw).await?;
    let project = c.get(&format!("groups/{group}/project")).await?;
    let key = iid.to_string();
    let found = project["items"]
        .as_array()
        .and_then(|arr| arr.iter().find(|it| it["id"].as_str() == Some(&key)))
        .cloned()
        .ok_or_else(|| format!("item not found: {raw}"))?;
    Ok((iid, found))
}

fn default_brief(
    d: &Dispatch,
    task_id: &str,
    item_key: Option<&str>,
    agent: &Value,
    checkout: &Value,
    summary: &str,
) -> String {
    let mut parts = vec![format!("@{} Assignment for task {task_id}", d.name)];
    if let Some(key) = item_key {
        parts.push(format!("(item {key})"));
    }
    if let Some(path) = checkout["worktree_path"]
        .as_str()
        .or_else(|| agent["worktree_path"].as_str())
    {
        parts.push(format!("in worktree {path}"));
    }
    if let Some(branch) = checkout["branch"].as_str().or(d.branch.as_deref()) {
        parts.push(format!("on branch {branch}"));
    }
    format!("{}: {summary}", parts.join(" "))
}

pub async fn execute_dispatch(c: &Client, d: &Dispatch) -> Result {
    let item_info = match d.item.as_deref() {
        Some(raw) => Some(find_item(c, d.group, raw).await?),
        None => None,
    };
    let summary_text = if d.summary.is_some() || d.summary_file.is_some() {
        read_text(d.summary.as_deref(), d.summary_file.as_deref(), "summary")?
    } else {
        d.title.clone()
    };
    let brief_override = if d.brief.is_some() || d.brief_file.is_some() {
        Some(read_text(
            d.brief.as_deref(),
            d.brief_file.as_deref(),
            "brief",
        )?)
    } else {
        None
    };
    let mut spawn_body = json!({
        "name": d.name,
        "template": d.template,
        "model": d.model,
        "task_kind": d.kind,
        "tier_reason": d.tier_reason,
        "tags": d.tags,
        "worktree": !d.no_worktree,
    });
    if let Some(branch) = &d.branch {
        spawn_body["branch"] = json!(branch);
    }
    if let Some(repo) = &d.repo_root {
        spawn_body["repo_root"] = json!(repo.canonicalize()?);
    }
    if let Some(base) = &d.base_branch {
        spawn_body["base_branch"] = json!(base);
    }
    if let Some((iid, _)) = &item_info {
        spawn_body["item_id"] = json!(iid);
    }
    let spawned = c
        .post(&format!("groups/{}/agents", d.group), spawn_body)
        .await?;
    let agent_val = spawned["agent"].clone();
    let checkout_val = spawned["checkout"].clone();
    let agent_id = agent_val["id"]
        .as_str()
        .ok_or("spawn response missing agent id")?
        .to_string();

    let issuer_id = resolve_opt_agent(c, d.group, None).await?;
    let mut task_body = json!({
        "kind": d.kind,
        "assignee_agent_id": agent_id,
        "issuer_agent_id": issuer_id,
        "title": d.title,
        "summary": summary_text,
        "steps": d.steps,
        "wake": false,
    });
    if let Some((iid, _)) = &item_info {
        task_body["item_id"] = json!(iid);
    }
    let task_reply = c
        .post(&format!("groups/{}/tasks", d.group), task_body)
        .await?;
    let task_val = task_reply.get("task").cloned().unwrap_or(task_reply);
    let task_id = task_val["id"]
        .as_str()
        .ok_or("task response missing task id")?
        .to_string();

    let mut item_key = None;
    let item_val = if let Some((iid, existing)) = item_info {
        item_key = existing["key"].as_str().map(str::to_string);
        let mut task_ids: Vec<String> = existing["task_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        if !task_ids.iter().any(|id| id == &task_id) {
            task_ids.push(task_id.clone());
        }
        let mut patch = json!({
            "lane": "in_progress",
            "task_ids": task_ids,
            "assignee_agent_id": agent_id,
        });
        if let Some(cid) = checkout_val["id"].as_str() {
            patch["checkout_id"] = json!(cid);
        }
        let updated = c
            .patch(&format!("groups/{}/items/{iid}", d.group), patch)
            .await?;
        updated.get("item").cloned().unwrap_or(updated)
    } else {
        Value::Null
    };

    let brief_body = brief_override.unwrap_or_else(|| {
        default_brief(
            d,
            &task_id,
            item_key.as_deref(),
            &agent_val,
            &checkout_val,
            &summary_text,
        )
    });
    let post_reply = c
        .post(
            &format!("groups/{}/posts", d.group),
            json!({
                "author_agent_id": issuer_id,
                "body": brief_body,
                "mentions": [d.name],
                "wake": !d.no_wake,
            }),
        )
        .await?;
    let post_val = post_reply.get("post").cloned().unwrap_or(post_reply);

    Ok(json!({
        "agent": agent_val,
        "task": task_val,
        "checkout": checkout_val,
        "item": item_val,
        "post": post_val,
    }))
}

async fn find_task(c: &Client, group: Uuid, task_id: Uuid) -> Result<Value> {
    let reply = c.get(&format!("groups/{group}/tasks")).await?;
    let key = task_id.to_string();
    reply["tasks"]
        .as_array()
        .and_then(|arr| arr.iter().find(|t| t["id"].as_str() == Some(&key)))
        .cloned()
        .ok_or_else(|| format!("task not found: {task_id}").into())
}

async fn transition_task(
    c: &Client,
    group: Uuid,
    task_id: Uuid,
    action: &str,
    verdict: Option<&str>,
) -> Result<Value> {
    let reply = c
        .post(
            &format!("groups/{group}/tasks/{task_id}/transition"),
            json!({
                "action": action,
                "verdict": verdict,
                "wake": false,
            }),
        )
        .await?;
    Ok(reply.get("task").cloned().unwrap_or(reply))
}

async fn settle_task(
    c: &Client,
    group: Uuid,
    task_id: Uuid,
    verdict: Option<&str>,
) -> Result<Value> {
    let current = find_task(c, group, task_id).await?;
    match current["status"].as_str() {
        Some("submitted") => {
            transition_task(c, group, task_id, "verify", verdict).await?;
            transition_task(c, group, task_id, "settle", verdict).await
        }
        Some("verified") => transition_task(c, group, task_id, "settle", verdict).await,
        Some("settled") => Ok(current),
        _ => transition_task(c, group, task_id, "verify", verdict).await,
    }
}

fn repo_root_from_common(common_dir: &std::path::Path) -> PathBuf {
    if common_dir.file_name().and_then(|s| s.to_str()) == Some(".git")
        && let Some(parent) = common_dir.parent()
    {
        return parent.to_path_buf();
    }
    common_dir.to_path_buf()
}

fn resolve_settle_push_root(
    explicit: Option<&PathBuf>,
    wt_info: Option<&(PathBuf, ws::Checkout)>,
    item_val: &Value,
    branch_set: bool,
) -> Result<PathBuf> {
    if let Some(root) = explicit {
        return Ok(root.canonicalize()?);
    }
    if let Some((wt_root, checkout)) = wt_info {
        if branch_set {
            return Ok(repo_root_from_common(&checkout.ticket.common_dir).canonicalize()?);
        }
        return Ok(wt_root.clone());
    }
    if let Some(path) = item_val["repo_root"].as_str() {
        return Ok(PathBuf::from(path).canonicalize()?);
    }
    let out = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--show-toplevel"])
        .output();
    if let Ok(out) = out
        && out.status.success()
    {
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !raw.is_empty() {
            return Ok(PathBuf::from(raw).canonicalize()?);
        }
    }
    if let Some(raw) = std::env::var_os("WORKSHOP_REPO_ROOT")
        && !raw.is_empty()
    {
        return Ok(PathBuf::from(raw).canonicalize()?);
    }
    Err("missing --repo-root for --push".into())
}

pub async fn execute_settle(c: &Client, s: &Settle) -> Result {
    let wt_info = if let Some(path) = &s.remove_worktree {
        let root = path.canonicalize()?;
        let checkout = ws::check(&root)?;
        let dry = ws::finish(ws::FinishRequest {
            root: root.clone(),
            session_id: checkout.ticket.session_id,
            item: checkout.ticket.item.clone(),
            dry_run: true,
        })?;
        if dry.outcome != ws::FinishOutcome::Ready {
            let reason = dry
                .reason
                .unwrap_or_else(|| "worktree not ready to remove".into());
            return Err(reason.into());
        }
        Some((root, checkout))
    } else {
        None
    };

    let task_val = settle_task(c, s.group, s.task, s.verdict.as_deref()).await?;

    let item_val = if let Some(raw_item) = &s.item {
        let iid = resolve_item(c, s.group, raw_item).await?;
        let command = s
            .verify_cmd
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("workshop settle");
        let head_sha = wt_info.as_ref().map(|(_, ck)| ck.head_sha.clone());
        c.post(
            &format!("groups/{}/items/{iid}/verify", s.group),
            json!({
                "command": command,
                "passed": true,
                "head_sha": head_sha,
            }),
        )
        .await?;
        let patched = c
            .patch(
                &format!("groups/{}/items/{iid}", s.group),
                json!({"lane": "done"}),
            )
            .await?;
        patched.get("item").cloned().unwrap_or(patched)
    } else {
        Value::Null
    };

    let retired_val = if let Some(agent_raw) = &s.retire {
        let aid = resolve_agent(c, s.group, agent_raw).await?;
        let reply = c
            .post(
                &format!("groups/{}/agents/{aid}/retire", s.group),
                json!({"reason": s.retire_reason}),
            )
            .await?;
        reply.get("agent").cloned().unwrap_or(reply)
    } else {
        Value::Null
    };

    let push_val = if s.push {
        let push_root = resolve_settle_push_root(
            s.repo_root.as_ref(),
            wt_info.as_ref(),
            &item_val,
            s.branch.is_some(),
        )?;
        json!(ws::push(
            &push_root,
            s.branch.as_deref(),
            Some(&s.remote),
            None
        )?)
    } else {
        Value::Null
    };

    let worktree_val = if let Some((wt_root, checkout)) = wt_info {
        json!(ws::finish(ws::FinishRequest {
            root: wt_root,
            session_id: checkout.ticket.session_id,
            item: checkout.ticket.item,
            dry_run: false,
        })?)
    } else {
        Value::Null
    };

    Ok(json!({
        "task": task_val,
        "item": item_val,
        "retired": retired_val,
        "worktree": worktree_val,
        "push": push_val,
    }))
}
