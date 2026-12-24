use super::limit::RATE_LIMITED_CODE;
use crate::{Api, App, Failure, Store, auth::Mode};
use axum::http::StatusCode;
use serde_json::json;
use workshop_core::{AgentId, ChannelId, ChannelSecurityKind, ChannelSecuritySeverity, GroupId};

pub(crate) const USER_READ_CODE: &str = "user_identity_read_non_delegable";

#[derive(Clone, Debug)]
pub(crate) struct ReadCaller {
    pub(crate) group_id: Option<GroupId>,
    pub(crate) agent_id: Option<AgentId>,
    pub(crate) lease_id: Option<String>,
    pub(crate) session_key: String,
    pub(crate) is_operator: bool,
    pub(crate) actor_label: Option<String>,
}

pub(crate) fn secretary_reader(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator) || mode.secretary_member(db).is_ok() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN.into())
    }
}

pub(crate) fn member_reader(mode: &Mode, db: &Store) -> Api<ReadCaller> {
    if matches!(mode, Mode::Operator) {
        return Ok(ReadCaller {
            group_id: None,
            agent_id: None,
            lease_id: None,
            session_key: "operator".into(),
            is_operator: true,
            actor_label: Some("Operator".into()),
        });
    }
    let lease = mode.lease(db)?.ok_or(StatusCode::FORBIDDEN)?;
    let agent = db
        .get_agent(lease.agent_id)?
        .filter(|a| !a.is_retired())
        .ok_or(StatusCode::FORBIDDEN)?;
    let _group = db
        .get_group(lease.group_id)?
        .filter(|g| !g.is_retired())
        .ok_or(StatusCode::FORBIDDEN)?;
    let lease_id = lease.id.to_string();
    let session_key = if lease_id.is_empty() {
        lease.agent_id.to_string()
    } else {
        lease_id.clone()
    };
    Ok(ReadCaller {
        group_id: Some(lease.group_id),
        agent_id: Some(lease.agent_id),
        lease_id: Some(lease_id),
        session_key,
        is_operator: false,
        actor_label: Some(agent.name),
    })
}

pub(crate) fn check_user_read(
    mode: &Mode,
    db: &Store,
    channel_id: ChannelId,
    caller: &ReadCaller,
    is_user: bool,
) -> Api<()> {
    if !is_user || caller.is_operator || mode.secretary_leader(db).ok().flatten().is_some() {
        return Ok(());
    }
    let sec = crate::bridge::channel::alert::make_security_event(
        channel_id,
        None,
        None,
        "api",
        ChannelSecuritySeverity::High,
        ChannelSecurityKind::PolicyDenial,
        USER_READ_CODE,
        "user identity IM read is restricted",
        Some(json!({"code": USER_READ_CODE, "actor": caller.actor_label}).to_string()),
        vec![USER_READ_CODE.into()],
        None,
        caller.actor_label.clone(),
    );
    let _ = db.record_security_event(&sec);
    let body = json!({"error": "user identity IM read is restricted", "code": USER_READ_CODE});
    Err(Failure(StatusCode::FORBIDDEN, body.to_string()))
}

pub(crate) fn enforce_read_limit(
    app: &App,
    db: &Store,
    channel_id: Option<ChannelId>,
    caller: &ReadCaller,
) -> Api<()> {
    if caller.is_operator {
        return Ok(());
    }
    let channel_scope = channel_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "all".into());
    let group_key = caller
        .group_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "none".into());
    let Err(denied) = app
        .read_limit
        .check(&channel_scope, &caller.session_key, &group_key)
    else {
        return Ok(());
    };
    let scope_key = if denied.scope == "session" {
        &caller.session_key
    } else {
        &group_key
    };
    let audit_key = format!("{}:{channel_scope}:{scope_key}", denied.scope);
    if app.read_limit.should_audit(&audit_key) {
        let target = channel_id.or_else(|| {
            db.list_channels()
                .ok()
                .and_then(|xs| xs.first().map(|c| c.id))
        });
        if let Some(cid) = target {
            let detail = json!({
                "scope": denied.scope,
                "group_id": caller.group_id,
                "agent_id": caller.agent_id,
                "lease_id": caller.lease_id,
                "limit": denied.limit,
                "window_secs": denied.window_secs,
                "retry_after_secs": denied.retry_after_secs,
            });
            let sec = crate::bridge::channel::alert::make_security_event(
                cid,
                None,
                None,
                "api",
                ChannelSecuritySeverity::Warning,
                ChannelSecurityKind::PolicyDenial,
                RATE_LIMITED_CODE,
                "channel read rate limit exceeded",
                Some(detail.to_string()),
                vec![RATE_LIMITED_CODE.into()],
                None,
                caller.actor_label.clone(),
            );
            let _ = db.record_security_event(&sec);
        }
    }
    Err(Failure(
        StatusCode::TOO_MANY_REQUESTS,
        denied.body().to_string(),
    ))
}
