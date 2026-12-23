use super::*;

pub mod args;
pub use args::*;

fn self_agent_id() -> Result<Uuid> {
    let raw = env::var("WORKSHOP_AGENT_ID")
        .map_err(|_| "missing WORKSHOP_AGENT_ID environment variable for --mine")?;
    Ok(raw
        .trim()
        .parse::<Uuid>()
        .map_err(|_| "invalid WORKSHOP_AGENT_ID environment variable")?)
}

async fn transition(c: &Client, tr: &Transition, action: &str, wake: bool, settle: bool) -> Result {
    let endpoint = if action == "reopen" {
        "reopen"
    } else {
        "transition"
    };
    let path = format!("groups/{}/tasks/{}/{endpoint}", tr.group, tr.task);
    let verdict = optional_text(
        c,
        tr.group,
        tr.verdict.as_deref(),
        tr.verdict_file.as_deref(),
        tr.from_material.as_deref(),
    )
    .await?;
    let verdict = verdict.or_else(|| settle.then(|| "pass".into()));
    let mut body =
        json!({"action":action,"verdict":verdict,"material_ids":tr.material_ids,"wake":wake});
    if settle {
        body["settle"] = json!(true);
    }
    if tr.keep_agent {
        body["keep_agent"] = json!(true);
    }
    c.post(&path, body).await
}

async fn optional_text(
    c: &Client,
    group: Uuid,
    text: Option<&str>,
    file: Option<&Path>,
    key: Option<&str>,
) -> Result<Option<String>> {
    if text.is_none() && file.is_none() && key.is_none() {
        return Ok(None);
    }
    Ok(Some(
        resolve_text_or_material(c, group, text, file, key, "verdict").await?,
    ))
}

struct Filter<'a> {
    mine: bool,
    status: Option<Taskstatus>,
    assignee: Option<&'a str>,
    open: bool,
    brief: bool,
    page: &'a group::PageArgs,
}

fn compact(item: &mut Value) {
    let Some(map) = item.as_object_mut() else {
        return;
    };
    if let Some(summary) = map.remove("summary") {
        map.insert(
            "summary_bytes".into(),
            json!(summary.as_str().map_or(0, str::len)),
        );
    }
    if let Some(steps) = map.remove("steps") {
        let list = steps.as_array().cloned().unwrap_or_default();
        let done = list.iter().filter(|s| s["status"] == "done").count();
        map.insert("step_count".into(), json!(list.len()));
        map.insert("steps_done".into(), json!(done));
    }
}

async fn list_tasks(c: &Client, group: Uuid, f: Filter<'_>) -> Result {
    let aid = if f.mine {
        Some(self_agent_id()?)
    } else {
        resolve_opt_agent(c, group, f.assignee).await?
    };
    let mut query = Vec::new();
    if f.open {
        query.push("open=true".to_string());
    }
    if f.brief {
        query.push("brief=true".to_string());
    }
    if let Some(target_status) = f.status {
        query.push(format!("status={}", target_status.slug()));
    }
    let path = f.page.path(&format!("groups/{group}/tasks"), query);
    let mut reply = c.get(&path).await?;
    let Some(items) = reply["tasks"].as_array_mut() else {
        return Ok(reply);
    };
    if let Some(target_aid) = aid {
        let key = target_aid.to_string();
        items.retain(|item| item["assignee_agent_id"].as_str() == Some(key.as_str()));
    }
    if let Some(target_status) = f.status {
        let slug = target_status.slug();
        items.retain(|item| item["status"].as_str() == Some(slug));
    }
    if f.open {
        items.retain(|item| {
            !matches!(
                item["status"].as_str(),
                Some("verified" | "settled" | "cancelled")
            )
        });
    }
    if f.brief {
        items.iter_mut().for_each(compact);
    }
    Ok(reply)
}

async fn show_task(c: &Client, group: Uuid, task: Uuid) -> Result {
    let reply = c
        .get(&format!("groups/{group}/tasks?full=true&limit=100"))
        .await?;
    let key = task.to_string();
    let found = reply["tasks"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|item| item["id"].as_str() == Some(key.as_str()))
        })
        .cloned()
        .ok_or_else(|| format!("task not found: {task}"))?;
    Ok(json!({"task": found}))
}

fn parse_step_update(raw: &str) -> Result<Value> {
    let Some((id, status)) = raw.split_once(':') else {
        return Err(format!("invalid --step format (expected ID:STATUS): {raw}").into());
    };
    let id = id.trim();
    let status = status.trim().to_ascii_lowercase();
    if id.is_empty() || !matches!(status.as_str(), "pending" | "doing" | "done" | "blocked") {
        return Err(format!(
            "invalid --step value (expected ID:pending|doing|done|blocked): {raw}"
        )
        .into());
    }
    Ok(json!({ "id": id, "status": status }))
}

pub async fn execute(c: &Client, t: &Task) -> Result {
    use Task::*;
    match t {
        List {
            group,
            mine,
            status,
            assignee,
            open,
            brief,
            page,
        } => {
            let filter = Filter {
                mine: *mine,
                status: *status,
                assignee: assignee.as_deref(),
                open: *open,
                brief: *brief,
                page,
            };
            list_tasks(c, *group, filter).await
        }
        Show {
            target,
            group,
            task,
        } => {
            let tid = target
                .or(*task)
                .ok_or("missing task id (pass <ID> or --task <ID>)")?;
            show_task(c, *group, tid).await
        }
        Create {
            group,
            kind,
            assignee,
            issuer,
            title,
            summary,
            summary_file,
            from_material,
            repair_budget,
            item,
            parent,
            steps,
            material_ids,
            wake,
        } => {
            let text = resolve_text_or_material(
                c,
                *group,
                summary.as_deref(),
                summary_file.as_deref(),
                from_material.as_deref(),
                "summary",
            )
            .await?;
            let assignee_agent_id = resolve_agent(c, *group, assignee).await?;
            let issuer_agent_id = resolve_opt_agent(c, *group, issuer.as_deref()).await?;
            let item_id = match item.as_deref() {
                Some(raw) => Some(super::project::resolve_item(c, *group, raw).await?),
                None => None,
            };
            let body = json!({
                "kind": kind,
                "assignee_agent_id": assignee_agent_id,
                "issuer_agent_id": issuer_agent_id,
                "title": title,
                "summary": text,
                "repair_budget": repair_budget,
                "item_id": item_id,
                "parent_task_id": parent,
                "steps": steps,
                "material_ids": material_ids,
                "wake": wake,
            });
            c.post(&format!("groups/{group}/tasks"), body).await
        }
        Progress {
            group,
            task,
            phase,
            progress,
            note,
            steps,
        } => send_progress(c, *group, *task, *phase, *progress, note.as_deref(), steps).await,
        Submit(s) => {
            let summary = optional_text(
                c,
                s.group,
                s.summary.as_deref(),
                s.summary_file.as_deref(),
                s.from_material.as_deref(),
            )
            .await?;
            let path = format!("groups/{}/tasks/{}/transition", s.group, s.task);
            c.post(&path,json!({"action":"submit","verdict":summary,"material_ids":s.material_ids,"wake":s.wake,"notify":s.notify})).await
        }
        Reject(r) => transition(c, &r.base, "reject", r.wake, false).await,
        Verify(v) => transition(c, &v.base, "verify", false, v.settle).await,
        Repair(t) => transition(c, t, "repair", false, false).await,
        Settle(v) => {
            transition(
                c,
                &v.base,
                if v.verify { "verify" } else { "settle" },
                false,
                v.verify,
            )
            .await
        }
        Reopen(t) => transition(c, t, "reopen", false, false).await,
        Cancel(t) => transition(c, t, "cancel", false, false).await,
    }
}

async fn send_progress(
    c: &Client,
    group: Uuid,
    task: Uuid,
    phase: Option<Taskphase>,
    progress: Option<u8>,
    note: Option<&str>,
    steps: &[String],
) -> Result {
    let mut body = serde_json::Map::new();
    if let Some(p) = phase {
        body.insert("phase".into(), json!(p));
    }
    if let Some(pct) = progress {
        body.insert("progress".into(), json!(pct));
    }
    if let Some(text) = note {
        let trimmed = text.trim();
        let val = if trimmed.is_empty() {
            Value::Null
        } else {
            json!(trimmed)
        };
        body.insert("status_note".into(), val);
    }
    if !steps.is_empty() {
        let updates = steps
            .iter()
            .map(|s| parse_step_update(s))
            .collect::<Result<Vec<_>>>()?;
        body.insert("step_updates".into(), Value::Array(updates));
    }
    c.post(
        &format!("groups/{group}/tasks/{task}/progress"),
        Value::Object(body),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn keep_agent_flags_parse() {
        let parsed = crate::Cli::try_parse_from([
            "workshop",
            "task",
            "settle",
            "--group",
            "00000000-0000-0000-0000-000000000001",
            "--task",
            "00000000-0000-0000-0000-000000000002",
            "--keep-agent",
        ])
        .unwrap();
        let crate::Action::Task(Task::Settle(value)) = parsed.cmd else {
            panic!()
        };
        assert!(value.base.keep_agent);
        let parsed = crate::Cli::try_parse_from([
            "workshop",
            "task",
            "cancel",
            "--group",
            "00000000-0000-0000-0000-000000000001",
            "--task",
            "00000000-0000-0000-0000-000000000002",
            "--keep-agent",
        ])
        .unwrap();
        let crate::Action::Task(Task::Cancel(value)) = parsed.cmd else {
            panic!()
        };
        assert!(value.keep_agent);
    }
}
