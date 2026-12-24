use super::{admin, now, secretary_reader};
use crate::{auth::Mode, bridge::channel, *};
use axum::extract::{Path, State};
use serde::Deserialize;

#[derive(Deserialize, Default)]
pub struct CircuitPatch {
    pub mode: Option<CircuitMode>,
    pub per_sender_limit: Option<u32>,
    pub per_sender_window_secs: Option<u64>,
    pub per_chat_limit: Option<u32>,
    pub per_chat_window_secs: Option<u64>,
    pub per_channel_limit: Option<u32>,
    pub per_channel_window_secs: Option<u64>,
    pub global_limit: Option<u32>,
    pub global_window_secs: Option<u64>,
    pub cooldown_secs: Option<u64>,
    pub quota_floor_pct: Option<f64>,
    pub quarantine_reply: Option<String>,
    pub clear_quarantine_reply: Option<bool>,
    pub degrade_reply: Option<String>,
    pub clear_degrade_reply: Option<bool>,
    pub silent_degrade: Option<bool>,
    pub reply_cooldown_secs: Option<u64>,
}

#[derive(Deserialize)]
pub struct RuleCreate {
    pub priority: Option<i32>,
    pub enabled: Option<bool>,
    pub chat_type: Option<String>,
    pub chat_id: Option<String>,
    pub sender_id: Option<String>,
    pub prefix: Option<String>,
    pub keyword: Option<String>,
    pub action: RuleAction,
    pub cooldown_secs: Option<u64>,
}

#[derive(Deserialize, Default)]
pub struct RulePatch {
    pub priority: Option<i32>,
    pub enabled: Option<bool>,
    pub chat_type: Option<String>,
    pub clear_chat_type: Option<bool>,
    pub chat_id: Option<String>,
    pub clear_chat_id: Option<bool>,
    pub sender_id: Option<String>,
    pub clear_sender_id: Option<bool>,
    pub prefix: Option<String>,
    pub clear_prefix: Option<bool>,
    pub keyword: Option<String>,
    pub clear_keyword: Option<bool>,
    pub action: Option<RuleAction>,
    pub cooldown_secs: Option<u64>,
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let t = v.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    })
}

fn apply_opt(field: &mut Option<String>, next: Option<String>, clear: Option<bool>) {
    if clear == Some(true) {
        *field = None;
    } else if let Some(val) = next {
        *field = clean_opt(Some(val));
    }
}

fn apply_circuit_patch(cfg: &mut BreakerConfig, req: &CircuitPatch) {
    if let Some(v) = req.mode {
        cfg.mode = v;
    }
    if let Some(v) = req.per_sender_limit {
        cfg.per_sender_limit = v;
    }
    if let Some(v) = req.per_sender_window_secs {
        cfg.per_sender_window_secs = v;
    }
    if let Some(v) = req.per_chat_limit {
        cfg.per_chat_limit = v;
    }
    if let Some(v) = req.per_chat_window_secs {
        cfg.per_chat_window_secs = v;
    }
    if let Some(v) = req.per_channel_limit {
        cfg.per_channel_limit = v;
    }
    if let Some(v) = req.per_channel_window_secs {
        cfg.per_channel_window_secs = v;
    }
    if let Some(v) = req.global_limit {
        cfg.global_limit = v;
    }
    if let Some(v) = req.global_window_secs {
        cfg.global_window_secs = v;
    }
    if let Some(v) = req.cooldown_secs {
        cfg.cooldown_secs = v;
    }
    if let Some(v) = req.quota_floor_pct {
        cfg.quota_floor_pct = v;
    }
    apply_opt(
        &mut cfg.quarantine_reply,
        req.quarantine_reply.clone(),
        req.clear_quarantine_reply,
    );
    apply_opt(
        &mut cfg.degrade_reply,
        req.degrade_reply.clone(),
        req.clear_degrade_reply,
    );
    if let Some(v) = req.silent_degrade {
        cfg.silent_degrade = v;
    }
    if let Some(v) = req.reply_cooldown_secs {
        cfg.reply_cooldown_secs = v;
    }
}

pub async fn get_circuit(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let t = now();
    let (cfg, counts, routes) = {
        let db = app.db.lock().await;
        secretary_reader(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let cfg = db.channel_breaker_or_default(id)?;
        let counts = db.channel_admission_counts_today(id, t)?;
        let routes = db.list_channel_routes(Some(id))?;
        (cfg, counts, routes)
    };
    let snapshot = app.quota.snapshot().await;
    let db = app.db.lock().await;
    let quota_minimum = channel::admission::channel_quota_minimum(&db, &routes, &snapshot);
    drop(db);
    let engine = channel::admission::engine(&app.config.dir);
    let status = engine
        .lock()
        .await
        .status_with_quota(&cfg, counts, quota_minimum, t);
    Ok(Json(json!({ "config": cfg, "status": status })))
}

pub async fn patch_circuit(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<CircuitPatch>,
) -> Api {
    let t = now();
    let reset = matches!(req.mode, Some(CircuitMode::Auto | CircuitMode::Closed));
    let (cfg, counts, routes) = {
        let db = app.db.lock().await;
        admin(&mode, &db)?;
        db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let mut cfg = db.channel_breaker_or_default(id)?;
        apply_circuit_patch(&mut cfg, &req);
        cfg.updated_at = t;
        cfg.validate()
            .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
        db.save_channel_breaker(&cfg)?;
        let counts = db.channel_admission_counts_today(id, t)?;
        let routes = db.list_channel_routes(Some(id))?;
        (cfg, counts, routes)
    };
    let snapshot = app.quota.snapshot().await;
    let db = app.db.lock().await;
    let quota_minimum = channel::admission::channel_quota_minimum(&db, &routes, &snapshot);
    drop(db);
    let engine = channel::admission::engine(&app.config.dir);
    let status = {
        let mut guard = engine.lock().await;
        if reset {
            guard.reset_channel(id);
        }
        guard.status_with_quota(&cfg, counts, quota_minimum, t)
    };
    Ok(Json(json!({ "config": cfg, "status": status })))
}

pub async fn list_rules(State(app): State<App>, mode: Mode, Path(id): Path<ChannelId>) -> Api {
    let db = app.db.lock().await;
    secretary_reader(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(json!({ "rules": db.list_channel_rules(id)? })))
}

pub async fn create_rule(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ChannelId>,
    Json(req): Json<RuleCreate>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    admin(&mode, &db)?;
    db.get_channel(id)?.ok_or(StatusCode::NOT_FOUND)?;
    let t = now();
    let rule = StaticRule {
        id: RuleId::new(),
        channel_id: id,
        priority: req.priority.unwrap_or(100),
        enabled: req.enabled.unwrap_or(true),
        chat_type: clean_opt(req.chat_type),
        chat_id: clean_opt(req.chat_id),
        sender_id: clean_opt(req.sender_id),
        prefix: clean_opt(req.prefix),
        keyword: clean_opt(req.keyword),
        action: req.action,
        cooldown_secs: req.cooldown_secs.unwrap_or(0),
        created_at: t,
        updated_at: t,
    };
    rule.validate()
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    db.save_channel_rule(&rule)?;
    Ok((StatusCode::CREATED, Json(json!({ "rule": rule }))))
}

pub async fn update_rule(
    State(app): State<App>,
    mode: Mode,
    Path((id, rid)): Path<(ChannelId, RuleId)>,
    Json(req): Json<RulePatch>,
) -> Api {
    let db = app.db.lock().await;
    admin(&mode, &db)?;
    let mut rule = db
        .get_channel_rule(rid)?
        .filter(|r| r.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if let Some(v) = req.priority {
        rule.priority = v;
    }
    if let Some(v) = req.enabled {
        rule.enabled = v;
    }
    apply_opt(&mut rule.chat_type, req.chat_type, req.clear_chat_type);
    apply_opt(&mut rule.chat_id, req.chat_id, req.clear_chat_id);
    apply_opt(&mut rule.sender_id, req.sender_id, req.clear_sender_id);
    apply_opt(&mut rule.prefix, req.prefix, req.clear_prefix);
    apply_opt(&mut rule.keyword, req.keyword, req.clear_keyword);
    if let Some(v) = req.action {
        rule.action = v;
    }
    if let Some(v) = req.cooldown_secs {
        rule.cooldown_secs = v;
    }
    rule.updated_at = now();
    rule.validate()
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e))?;
    db.save_channel_rule(&rule)?;
    Ok(Json(json!({ "rule": rule })))
}

pub async fn delete_rule(
    State(app): State<App>,
    mode: Mode,
    Path((id, rid)): Path<(ChannelId, RuleId)>,
) -> Api {
    let db = app.db.lock().await;
    admin(&mode, &db)?;
    db.get_channel_rule(rid)?
        .filter(|r| r.channel_id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    db.delete_channel_rule(rid)?;
    Ok(Json(json!({ "deleted": true, "rule_id": rid })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_patch_persists_silent_degrade() {
        let now = now();
        let channel_id = ChannelId::new();
        let mut config = BreakerConfig::default_for(channel_id, now);
        apply_circuit_patch(
            &mut config,
            &CircuitPatch {
                silent_degrade: Some(true),
                ..Default::default()
            },
        );
        assert!(config.silent_degrade);
    }
}
