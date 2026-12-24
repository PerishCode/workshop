use crate::{auth::Mode, *};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{delete, get},
};
use serde::Deserialize;

const LEAF_FORBIDDEN: &str = "leaf workers cannot schedule timers; escalate to your Leader";

#[derive(Deserialize, Default)]
pub struct ListQuery {
    group_id: Option<GroupId>,
    all: Option<bool>,
    include_inactive: Option<bool>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct CreateTimer {
    #[serde(default)]
    group_id: Option<GroupId>,
    #[serde(default)]
    target_agent_id: Option<AgentId>,
    #[serde(default)]
    delay_secs: Option<u64>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    fire_at: Option<Clock>,
    #[serde(default)]
    interval_secs: Option<u64>,
    #[serde(default)]
    max_runs: Option<u32>,
    #[serde(default)]
    active_hours: Option<String>,
    prompt: String,
}

enum Caller {
    Operator,
    SecretaryExecutive(Agent),
    Leader(Agent),
}

pub fn router() -> Router<App> {
    Router::new()
        .route("/timers", get(list).post(create))
        .route("/timers/{id}", delete(cancel))
}

fn bad_request(msg: impl Into<String>) -> Failure {
    Failure(StatusCode::BAD_REQUEST, msg.into())
}

fn leaf_forbidden() -> Failure {
    Failure(
        StatusCode::FORBIDDEN,
        json!({"error": LEAF_FORBIDDEN, "code": "timer_leaf_forbidden"}).to_string(),
    )
}

fn concurrency_limit(active_count: usize) -> Failure {
    Failure(
        StatusCode::CONFLICT,
        json!({
            "error": "active timer limit (3) reached for group; cancel or reuse an existing timer first",
            "code": "timer_concurrency_limit",
            "active_count": active_count,
            "limit": TIMER_GROUP_LIMIT,
        })
        .to_string(),
    )
}

fn is_secretary_deputy(agent: &Agent) -> bool {
    agent.tags.iter().any(|t| t == "secretary:deputy")
}

fn authorize_write(mode: &Mode, db: &Store) -> Api<Caller> {
    let Some(lease) = mode.lease(db)? else {
        return Ok(Caller::Operator);
    };
    let agent = db
        .get_agent(lease.agent_id)?
        .filter(|a| !a.is_retired())
        .ok_or(StatusCode::FORBIDDEN)?;
    let sec_id = db.get_secretary_config()?.group_id;
    let in_active_sec = sec_id == Some(lease.group_id)
        && db
            .get_group(lease.group_id)?
            .is_some_and(|g| !g.is_retired());
    if in_active_sec && (agent.is_leader() || is_secretary_deputy(&agent)) {
        return Ok(Caller::SecretaryExecutive(agent));
    }
    if agent.is_leader() {
        return Ok(Caller::Leader(agent));
    }
    Err(leaf_forbidden())
}

fn group_leader_target(db: &Store, group_id: GroupId) -> Api<AgentId> {
    let group = db.get_group(group_id)?.ok_or(StatusCode::NOT_FOUND)?;
    if group.is_retired() {
        return Err(Failure(StatusCode::CONFLICT, "group is retired".into()));
    }
    let leader_id = group
        .leader_agent_id
        .ok_or_else(|| bad_request("target group has no active leader"))?;
    let leader = db
        .get_agent(leader_id)?
        .filter(|a| !a.is_retired())
        .ok_or_else(|| bad_request("target group has no active leader"))?;
    Ok(leader.id)
}

fn resolve_operator_target(
    db: &Store,
    requested_group: Option<GroupId>,
    requested_agent: Option<AgentId>,
) -> Api<(GroupId, AgentId, Option<AgentId>)> {
    let group_id = match requested_group {
        Some(gid) => gid,
        None => db
            .get_secretary_config()?
            .group_id
            .ok_or_else(|| bad_request("group_id is required"))?,
    };
    let Some(aid) = requested_agent else {
        return Ok((group_id, group_leader_target(db, group_id)?, None));
    };
    ensure_active_group(db, group_id)?;
    let agent = db
        .get_agent(aid)?
        .filter(|a| a.group_id == group_id && !a.is_retired())
        .ok_or_else(|| bad_request("target_agent_id is invalid or retired"))?;
    Ok((group_id, agent.id, None))
}

fn ensure_active_group(db: &Store, group_id: GroupId) -> Api<()> {
    let group = db.get_group(group_id)?.ok_or(StatusCode::NOT_FOUND)?;
    if group.is_retired() {
        return Err(Failure(StatusCode::CONFLICT, "group is retired".into()));
    }
    Ok(())
}

fn resolve_target(
    db: &Store,
    caller: &Caller,
    requested_group: Option<GroupId>,
    requested_agent: Option<AgentId>,
) -> Api<(GroupId, AgentId, Option<AgentId>)> {
    match caller {
        Caller::Operator => resolve_operator_target(db, requested_group, requested_agent),
        Caller::SecretaryExecutive(agent) => {
            let gid = match requested_group {
                Some(g) if g != agent.group_id => g,
                _ => return Ok((agent.group_id, agent.id, Some(agent.id))),
            };
            Ok((gid, group_leader_target(db, gid)?, Some(agent.id)))
        }
        Caller::Leader(agent) => {
            if requested_group.is_some_and(|gid| gid != agent.group_id) {
                return Err(StatusCode::FORBIDDEN.into());
            }
            ensure_active_group(db, agent.group_id)?;
            Ok((agent.group_id, agent.id, Some(agent.id)))
        }
    }
}

fn validate_oneshot(delta: time::Duration, max_runs: Option<u32>, label: &str) -> Api<()> {
    let min_one = bridge::timer::min_oneshot_secs();
    if delta < time::Duration::seconds(min_one as i64)
        || delta > time::Duration::seconds(TIMER_MAX_ONESHOT_SECS as i64)
    {
        return Err(bad_request(format!(
            "one-shot {label} must be between {min_one}s and 30 days"
        )));
    }
    if max_runs.is_some_and(|n| n != 1) {
        return Err(bad_request("one-shot timer max_runs must be 1"));
    }
    Ok(())
}

fn validate_recurring(secs: u64, max_runs: Option<u32>) -> Api<u32> {
    let min_rec = bridge::timer::min_recurring_secs();
    if !(min_rec..=TIMER_MAX_ONESHOT_SECS).contains(&secs) {
        return Err(bad_request(format!(
            "recurring interval must be between {min_rec}s and 30 days"
        )));
    }
    let runs = max_runs.ok_or_else(|| bad_request("recurring timer requires max_runs (1..=24)"))?;
    if !(1..=TIMER_MAX_RUNS).contains(&runs) {
        return Err(bad_request(
            "recurring timer max_runs must be within 1..=24",
        ));
    }
    Ok(runs)
}

fn validate_schedule(input: &CreateTimer, now: Clock) -> Api<(TimerKind, Option<u64>, u32, Clock)> {
    match (input.delay_secs, input.fire_at, input.interval_secs) {
        (Some(secs), None, None) => {
            let delta = time::Duration::seconds(secs as i64);
            validate_oneshot(delta, input.max_runs, "delay")?;
            Ok((TimerKind::OneShot, None, 1, now + delta))
        }
        (None, Some(at), None) => {
            validate_oneshot(at - now, input.max_runs, "fire_at")?;
            Ok((TimerKind::OneShot, None, 1, at))
        }
        (None, None, Some(secs)) => {
            let runs = validate_recurring(secs, input.max_runs)?;
            let next = now + time::Duration::seconds(secs as i64);
            Ok((TimerKind::Recurring, Some(secs), runs, next))
        }
        _ => Err(bad_request(
            "provide exactly one of delay_secs, fire_at, or interval_secs",
        )),
    }
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<CreateTimer>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    let caller = authorize_write(&mode, &db)?;
    let (group_id, target_agent_id, created_by_agent_id) =
        resolve_target(&db, &caller, input.group_id, input.target_agent_id)?;
    let prompt = input.prompt.trim().to_string();
    if prompt.is_empty() || prompt.chars().count() > TIMER_PROMPT_MAX_CHARS {
        return Err(bad_request(format!(
            "prompt must be non-empty and at most {TIMER_PROMPT_MAX_CHARS} chars"
        )));
    }
    let active_hours = match input.active_hours.as_deref() {
        Some(raw) => Some(ActiveHours::parse(raw).map_err(bad_request)?),
        None => None,
    };
    let now = Clock::now_utc();
    let (kind, interval_secs, max_runs, next_fire_at) = validate_schedule(&input, now)?;
    let active_count = db.count_active_timers(group_id)?;
    if active_count >= TIMER_GROUP_LIMIT {
        return Err(concurrency_limit(active_count));
    }
    let timer = Timer {
        id: TimerId::new(),
        group_id,
        target_agent_id,
        created_by_agent_id,
        kind,
        prompt,
        interval_secs,
        max_runs,
        run_count: 0,
        quota_deferred_count: 0,
        active_hours,
        next_fire_at,
        last_fired_at: None,
        last_deferred_at: None,
        last_defer_reason: None,
        status: TimerStatus::Active,
        created_at: now,
        updated_at: now,
    };
    db.create_timer(&timer)?;
    Ok((StatusCode::CREATED, Json(json!({"timer": timer}))))
}

fn list_scope(mode: &Mode, db: &Store, q: &ListQuery) -> Api<Option<GroupId>> {
    let want_all = q.all.unwrap_or(false);
    let Some(lease) = mode.lease(db)? else {
        return Ok(if want_all { None } else { q.group_id });
    };
    let is_sec = mode.secretary_member(db).is_ok_and(|v| v.is_some());
    if is_sec {
        return Ok(if want_all {
            None
        } else {
            Some(q.group_id.unwrap_or(lease.group_id))
        });
    }
    if want_all || q.group_id.is_some_and(|gid| gid != lease.group_id) {
        return Err(StatusCode::FORBIDDEN.into());
    }
    Ok(Some(lease.group_id))
}

pub async fn list(State(app): State<App>, mode: Mode, Query(q): Query<ListQuery>) -> Api {
    let db = app.db.lock().await;
    let limit = q.limit.unwrap_or(200).clamp(1, 500);
    let include_inactive = q.include_inactive.unwrap_or(false);
    let group_id = list_scope(&mode, &db, &q)?;
    let timers = db.list_timers(group_id, include_inactive, limit)?;
    Ok(Json(json!({"timers": timers})))
}

pub async fn cancel(State(app): State<App>, mode: Mode, Path(id): Path<TimerId>) -> Api {
    let db = app.db.lock().await;
    let caller = authorize_write(&mode, &db)?;
    let mut timer = db.get_timer(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if let Caller::Leader(agent) = caller
        && timer.group_id != agent.group_id
    {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if timer.status.is_active() {
        timer.status = TimerStatus::Cancelled;
        timer.updated_at = Clock::now_utc();
        db.update_timer(&timer)?;
    }
    Ok(Json(json!({"timer": timer})))
}
