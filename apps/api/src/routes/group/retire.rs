use super::super::workspace;
use super::*;
use std::path::PathBuf;
use workshop_workspace as ws;

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
pub struct Retire {
    reason: Option<String>,
    #[serde(default = "yes")]
    prune_clean_worktrees: bool,
}

impl Default for Retire {
    fn default() -> Self {
        Self {
            reason: None,
            prune_clean_worktrees: true,
        }
    }
}

fn clean_reason(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub(crate) enum PruneOutcome {
    Retired {
        head_sha: String,
        outcome: ws::FinishOutcome,
    },
    Retain(String),
}

pub(crate) fn try_prune(path: PathBuf, base_branch: String, is_integrated: bool) -> PruneOutcome {
    if !path.exists() {
        return PruneOutcome::Retain("missing worktree directory".into());
    }
    let checked = match ws::check(&path) {
        Ok(c) => c,
        Err(e) => return PruneOutcome::Retain(e.to_string()),
    };
    if checked.dirty {
        return PruneOutcome::Retain("dirty worktree".into());
    }
    let base = if base_branch.trim().is_empty() {
        checked.ticket.upstream.branch.as_str()
    } else {
        base_branch.as_str()
    };
    if !is_integrated {
        match ws::unmerged_commits(&path, base) {
            Ok(0) => {}
            Ok(n) => return PruneOutcome::Retain(format!("{n} unmerged commit(s)")),
            Err(e) => return PruneOutcome::Retain(e.to_string()),
        }
    }
    match ws::finish(ws::FinishRequest {
        root: path,
        session_id: checked.ticket.session_id,
        item: checked.ticket.item,
        dry_run: false,
    }) {
        Ok(res) if res.outcome == ws::FinishOutcome::Removed => PruneOutcome::Retired {
            head_sha: res.head_sha,
            outcome: res.outcome,
        },
        Ok(res) => PruneOutcome::Retain(
            res.reason
                .unwrap_or_else(|| "finish retained worktree".into()),
        ),
        Err(e) => PruneOutcome::Retain(e.to_string()),
    }
}

fn retain_entry(c: &Checkout, reason: &str) -> Value {
    json!({
        "id": c.id,
        "worktree_path": c.worktree_path,
        "branch": c.branch,
        "state": c.state,
        "reason": reason,
    })
}

pub async fn retire(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    input: Option<Json<Retire>>,
) -> Api {
    let input = input.map(|Json(v)| v).unwrap_or_default();
    let reason = clean_reason(input.reason);
    let prune = input.prune_clean_worktrees;
    let targets: Vec<Agent> = {
        let db = app.db.lock().await;
        mode.operator_or_parent_or_secretary_l1_non_self(&db, id)?;
        ensure_active(&db, id)?;
        if db.has_active_child_groups(id)? {
            return Err(Failure(
                StatusCode::CONFLICT,
                "group has active child groups".into(),
            ));
        }
        db.list_agents(id)?
            .into_iter()
            .filter(|a| !a.is_retired())
            .collect()
    };
    let mut ops = Vec::with_capacity(targets.len());
    for target in &targets {
        ops.push(app.operation(target.id).await?);
    }
    for target in &targets {
        app.bridge.stop_agent(target).await?;
    }
    let (group, retired_agents, checkouts) = {
        let mut db = app.db.lock().await;
        let mut group = ensure_active(&db, id)?;
        let parent_id = group.parent_group_id;
        let now = Clock::now_utc();
        let mut retired_agents = 0usize;
        for a in db.list_agents(id)? {
            if a.is_retired() {
                continue;
            }
            if let Some(lid) = a.active_lease {
                pump::retire(&app, &mut db, lid, false)?;
            }
            app.inbox.clear(a.id);
            let mut updated = db.get_agent(a.id)?.ok_or(StatusCode::NOT_FOUND)?;
            updated.retired_at = Some(now);
            updated.retire_reason = Some("group retired".into());
            db.update_agent(&updated)?;
            app.emit(&db, Some(id), EventPayload::AgentChanged(updated))?;
            retired_agents += 1;
        }
        group.status = GroupStatus::Archived;
        group.retired_at = Some(now);
        group.retire_reason = reason;
        group.hint_muted = true;
        group.updated_at = now;
        db.update_group(&group)?;
        app.emit(&db, Some(id), EventPayload::GroupChanged(group.clone()))?;
        if let Some(pid) = parent_id
            && db
                .get_group(pid)?
                .is_some_and(|parent| !parent.is_retired())
        {
            crate::routes::board::system_post(
                &app,
                &mut db,
                pid,
                "child_retired",
                format!("Child {} ({}) retired", group.title, group.id),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )?;
        }
        if db.get_secretary_config()?.group_id == Some(id) {
            let cleared = SecretaryConfig::default();
            db.save_secretary_config(&cleared)?;
            app.emit(&db, None, EventPayload::SecretaryConfigChanged(cleared))?;
        }
        for mut alarm in db.list_wake_alarms(Some(id), Some(WakeStatus::Pending), 200)? {
            alarm.status = WakeStatus::Cancelled;
            db.update_wake_alarm(&alarm)?;
            app.emit(&db, Some(id), EventPayload::WakeChanged(alarm))?;
        }
        let _ = db.expire_timers_for_group(id, now);
        for mut item in db.list_dispatches(Some(DispatchStatus::Queued), Some(id), 200)? {
            item.status = DispatchStatus::Cancelled;
            item.updated_at = now;
            db.update_dispatch(&item)?;
            app.emit(&db, Some(id), EventPayload::DispatchChanged(item))?;
        }
        if db.get_feedback_config()?.group_id == Some(id) {
            let cleared = FeedbackConfig { group_id: None };
            db.save_feedback_config(&cleared)?;
            app.emit(&db, None, EventPayload::FeedbackConfigChanged(cleared))?;
        }
        let checkouts: Vec<Checkout> = db
            .list_checkouts(id)?
            .into_iter()
            .filter(|c| c.state != CheckoutState::Retired)
            .collect();
        (group, retired_agents, checkouts)
    };
    drop(ops);
    let mut retired_checkouts = Vec::new();
    let mut retained_checkouts = Vec::new();
    if !prune {
        for c in &checkouts {
            retained_checkouts.push(retain_entry(c, "prune disabled"));
        }
        return Ok(Json(json!({
            "group": group,
            "retired_agents": retired_agents,
            "retired_checkouts": retired_checkouts,
            "retained_checkouts": retained_checkouts,
        })));
    }
    for mut c in checkouts {
        let path = c.worktree_path.clone();
        let base_branch = c.base_branch.clone();
        let is_integrated = c.state == CheckoutState::Integrated;
        let outcome =
            workspace::run(move || Ok(try_prune(path, base_branch, is_integrated))).await?;
        match outcome {
            PruneOutcome::Retired { head_sha, outcome } => {
                c.state = CheckoutState::Retired;
                c.head_sha = Some(head_sha);
                c.finish_outcome = Some(workspace::outcome_slug(outcome).into());
                c.updated_at = Clock::now_utc();
                let db = app.db.lock().await;
                db.update_checkout(&c)?;
                app.emit(&db, Some(id), EventPayload::CheckoutChanged(c.clone()))?;
                retired_checkouts.push(c);
            }
            PruneOutcome::Retain(reason) => {
                retained_checkouts.push(retain_entry(&c, &reason));
            }
        }
    }
    Ok(Json(json!({
        "group": group,
        "retired_agents": retired_agents,
        "retired_checkouts": retired_checkouts,
        "retained_checkouts": retained_checkouts,
    })))
}
