use super::*;

pub async fn get_config(State(app): State<App>, mode: Mode) -> Api {
    let db = app.db.lock().await;
    mode.lease(&db)?;
    Ok(Json(json!({"hint": db.get_hint_config()?})))
}

#[derive(Deserialize)]
pub struct PatchConfig {
    enabled: Option<bool>,
    interval_mins: Option<u32>,
    condition: Option<HintCondition>,
    max_consecutive: Option<u32>,
    message: Option<String>,
}

pub async fn patch_config(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<PatchConfig>,
) -> Api {
    mode.operator()?;
    let db = app.db.lock().await;
    let mut cfg = db.get_hint_config()?;
    if let Some(enabled) = input.enabled {
        cfg.enabled = enabled;
    }
    if let Some(interval) = input.interval_mins {
        if !(1..=1440).contains(&interval) {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "interval_mins must be between 1 and 1440".into(),
            ));
        }
        cfg.interval_mins = HintCadence::snap_minutes(interval).minutes().unwrap_or(30);
    }
    if let Some(condition) = input.condition {
        cfg.condition = condition;
    }
    if let Some(max_consecutive) = input.max_consecutive {
        cfg.max_consecutive = max_consecutive;
    }
    if let Some(message) = input.message {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return Err(Failure(
                StatusCode::BAD_REQUEST,
                "message cannot be empty".into(),
            ));
        }
        cfg.message = trimmed.to_string();
    }
    db.save_hint_config(&cfg)?;
    app.emit(&db, None, EventPayload::HintConfigChanged(cfg.clone()))?;
    Ok(Json(json!({"hint": cfg})))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintAction {
    Mute,
    Unmute,
    Snooze,
}

#[derive(Deserialize)]
pub struct UpdateHint {
    action: Option<HintAction>,
    cadence: Option<HintCadence>,
    snooze_mins: Option<u32>,
    #[serde(default)]
    until_human: bool,
    #[serde(
        default = "template::missing_opt",
        deserialize_with = "template::present_opt"
    )]
    interval_mins: Option<Option<u32>>,
}

pub async fn update(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<GroupId>,
    Json(input): Json<UpdateHint>,
) -> Api {
    let db = app.db.lock().await;
    mode.operator_or_leader_or_secretary_l1(&db, id)?;
    let mut group = super::ensure_active(&db, id)?;
    if input.action.is_none() && input.cadence.is_none() && input.interval_mins.is_none() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "action, cadence, or interval_mins is required".into(),
        ));
    }
    let now = Clock::now_utc();
    match input.action {
        Some(HintAction::Mute) => {
            group.hint_muted = true;
            group.hint_until_human = false;
            group.hint_snoozed_until = None;
        }
        Some(HintAction::Unmute) => {
            group.hint_muted = false;
            group.hint_until_human = false;
            group.hint_snoozed_until = None;
            group.hint_consecutive = 0;
        }
        Some(HintAction::Snooze) => {
            group.hint_muted = false;
            if input.until_human {
                group.hint_until_human = true;
                group.hint_snoozed_until = None;
            } else {
                let mins = input.snooze_mins.unwrap_or(120).clamp(1, 10080);
                group.hint_until_human = false;
                group.hint_snoozed_until = Some(now + time::Duration::minutes(i64::from(mins)));
            }
        }
        None => {}
    }
    match input.interval_mins {
        Some(Some(m)) => {
            group.hint_interval_mins = HintCadence::snap_minutes(m.clamp(1, 1440)).minutes();
        }
        Some(None) => group.hint_interval_mins = None,
        None => {}
    }
    match input.cadence {
        Some(HintCadence::Off) => {
            group.hint_muted = true;
            group.hint_until_human = false;
            group.hint_snoozed_until = None;
        }
        Some(HintCadence::UntilHuman) => {
            group.hint_muted = false;
            group.hint_until_human = true;
            group.hint_snoozed_until = None;
        }
        Some(tier) => {
            group.hint_muted = false;
            group.hint_until_human = false;
            group.hint_snoozed_until = None;
            group.hint_consecutive = 0;
            group.hint_interval_mins = tier.minutes();
        }
        None => {}
    }
    group.updated_at = now;
    db.update_group(&group)?;
    app.emit(&db, Some(id), EventPayload::GroupChanged(group.clone()))?;
    Ok(Json(json!({"group": group})))
}
