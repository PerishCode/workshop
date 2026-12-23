use super::{
    hop::{can_act, next_hop},
    interact::load,
    vault, *,
};
use crate::inbox::interact::{pending_wake, receipt_wake, wake};
use workshop_core::{parse_path, split_secrets, validate_payload, validate_schema};

#[derive(Deserialize)]
pub struct Resolve {
    payload: Value,
    #[serde(default)]
    note: Option<String>,
}

fn bad(message: impl Into<String>) -> Failure {
    Failure(StatusCode::BAD_REQUEST, message.into())
}

pub(super) fn actor(mode: &Mode, db: &Store, item: &Interaction) -> Api<String> {
    let Some(lease) = mode.lease(db)? else {
        return Ok("operator".into());
    };
    if item.target == InteractionTarget::Secretary {
        return Ok("secretary".into());
    }
    Ok(format!("leader:{}", lease.group_id))
}

pub async fn resolve(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<InteractionId>,
    Json(req): Json<Resolve>,
) -> Api {
    let item = {
        let db = app.db.lock().await;
        let mut item = load(&mode, &db, id)?;
        can_act(&mode, &db, &item)?;
        let held = item.status == InteractionStatus::Held && matches!(mode, Mode::Operator);
        if item.status != InteractionStatus::Pending && !held {
            return Err(Failure(
                StatusCode::CONFLICT,
                "interaction is not pending".into(),
            ));
        }
        validate_payload(&item.schema, &req.payload).map_err(bad)?;
        let (redacted, plain, digests) = split_secrets(&item.schema, &req.payload);
        let burn = vault::run_action(&app, &db, &mode, &item, &req.payload, &plain)?;
        let keep = !plain.is_empty() && !burn;
        if keep {
            let (ciphertext, nonce) = vault::seal(&app.config.dir, item.id, &plain)?;
            let expires = Clock::now_utc() + vault::secret_ttl();
            db.put_interaction_secret(item.id, &ciphertext, &nonce, expires)?;
        }
        let now = Clock::now_utc();
        item.resolved_by = Some(actor(&mode, &db, &item)?);
        item.status = InteractionStatus::Resolved;
        item.redacted_payload = Some(redacted);
        item.secret_digests = digests;
        item.secret_burned = burn && !plain.is_empty();
        item.note = req.note.or(item.note);
        item.resolved_at = Some(now);
        item.updated_at = now;
        db.update_interaction(&item)?;
        let payload = EventPayload::InteractionChanged(item.clone());
        app.emit(&db, Some(item.source_group_id), payload)?;
        item
    };
    wake(&app, receipt_wake(&item)).await;
    Ok(Json(json!({"interaction": item})))
}

#[derive(Default, Deserialize)]
pub struct Escalate {
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    default_patch: Option<Value>,
    #[serde(default)]
    ttl_secs: Option<u64>,
    #[serde(default)]
    on_timeout: Option<TimeoutPolicy>,
}

fn merge(base: &mut Value, patch: &Value) {
    let (Some(into), Some(from)) = (base.as_object_mut(), patch.as_object()) else {
        *base = patch.clone();
        return;
    };
    for (key, value) in from {
        merge(into.entry(key.clone()).or_insert(Value::Null), value);
    }
}

pub async fn escalate(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<InteractionId>,
    body: Option<Json<Escalate>>,
) -> Api {
    let req = body.map(|Json(b)| b).unwrap_or_default();
    let (item, frame) = {
        let db = app.db.lock().await;
        let mut item = load(&mode, &db, id)?;
        can_act(&mode, &db, &item)?;
        if item.status != InteractionStatus::Pending {
            return Err(Failure(
                StatusCode::CONFLICT,
                "interaction is not pending".into(),
            ));
        }
        let (target, holder) = next_hop(&db, &item)?
            .ok_or_else(|| Failure(StatusCode::CONFLICT, "already at operator".into()))?;
        if let Some(ttl) = req.ttl_secs
            && !(INTERACT_TTL_MIN..=INTERACT_TTL_MAX).contains(&ttl)
        {
            return Err(bad("ttl_secs must be within 1..=86400"));
        }
        let to_human = target == InteractionTarget::Operator;
        let next_policy = req.on_timeout.unwrap_or(if to_human {
            TimeoutPolicy::Hold
        } else {
            item.on_timeout
        });
        let next_ttl = req.ttl_secs.unwrap_or(if to_human {
            INTERACT_TTL_HUMAN_DEFAULT
        } else {
            item.ttl_secs
        });
        if let Some(patch) = &req.default_patch {
            let base = item
                .schema
                .as_object_mut()
                .ok_or_else(|| bad("invalid schema"))?;
            merge(base.entry("default").or_insert(json!({})), patch);
            validate_schema(&item.schema, next_policy).map_err(bad)?;
        }
        let now = Clock::now_utc();
        item.target = target;
        item.holder_group_id = holder;
        item.ttl_secs = next_ttl;
        item.on_timeout = next_policy;
        item.expires_at = now + time::Duration::seconds(next_ttl as i64);
        item.note = req.note.or(item.note);
        item.updated_at = now;
        db.update_interaction(&item)?;
        let payload = EventPayload::InteractionChanged(item.clone());
        app.emit(&db, Some(item.source_group_id), payload)?;
        let frame = pending_wake(&db, &item);
        (item, frame)
    };
    if let Some(frame) = frame {
        wake(&app, frame).await;
    }
    Ok(Json(json!({"interaction": item})))
}

#[derive(Deserialize)]
pub struct Consume {
    #[serde(default)]
    paths: Vec<String>,
}

fn pick(plain: &BTreeMap<String, Value>, expr: &str) -> Option<Value> {
    let want = parse_path(expr).ok()?;
    plain.iter().find_map(|(key, value)| {
        let have = parse_path(key).ok()?;
        let rest = want.strip_prefix(have.as_slice())?;
        rest.iter().try_fold(value, |node, k| node.get(k)).cloned()
    })
}

fn gone(message: &str) -> Failure {
    Failure(StatusCode::GONE, message.into())
}

fn may_consume(item: &Interaction, group_id: GroupId) -> bool {
    item.source_group_id == group_id || item.consumer_group_id == Some(group_id)
}

pub async fn consume(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<InteractionId>,
    Json(req): Json<Consume>,
) -> Api {
    let db = app.db.lock().await;
    let mut item = load(&mode, &db, id)?;
    if mode
        .lease(&db)?
        .is_some_and(|l| !may_consume(&item, l.group_id))
    {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if item.status != InteractionStatus::Resolved {
        return Err(Failure(
            StatusCode::CONFLICT,
            "interaction is not resolved".into(),
        ));
    }
    let Some((ciphertext, nonce, expires)) = db.get_interaction_secret(id)? else {
        if item.secret_burned {
            return Err(gone("secrets already burned"));
        }
        return Err(StatusCode::NOT_FOUND.into());
    };
    let now = Clock::now_utc();
    let plain = if expires <= now {
        BTreeMap::new()
    } else {
        vault::open(&app.config.dir, id, &ciphertext, &nonce)?
    };
    let mut values = serde_json::Map::new();
    let wanted: Vec<String> = if req.paths.is_empty() {
        plain.keys().cloned().collect()
    } else {
        req.paths
    };
    for expr in &wanted {
        if let Some(value) = pick(&plain, expr) {
            values.insert(expr.clone(), value);
        }
    }
    let complete = !plain.is_empty() && values.len() == wanted.len();
    if !plain.is_empty() && !complete {
        return Err(bad("path is not a secret of this interaction"));
    }
    db.delete_interaction_secret(id)?;
    item.secret_burned = true;
    item.updated_at = now;
    db.update_interaction(&item)?;
    let lease = mode.lease(&db)?;
    crate::bridge::log::log_line(
        "interact",
        &json!({
            "interaction_id": id,
            "source_group_id": item.source_group_id,
            "consumer_group_id": lease
                .as_ref()
                .map_or_else(|| "operator".to_string(), |value| value.group_id.to_string()),
            "agent_id": lease
                .map_or_else(|| "operator".to_string(), |value| value.agent_id.to_string()),
        })
        .to_string(),
    );
    let payload = EventPayload::InteractionChanged(item.clone());
    app.emit(&db, Some(item.source_group_id), payload)?;
    if plain.is_empty() {
        return Err(gone("secrets expired"));
    }
    Ok(Json(json!({"values": values})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consumer_group_matches_source_or_grant() {
        let source = GroupId::new();
        let consumer = GroupId::new();
        let item = Interaction {
            id: InteractionId::new(),
            source_group_id: source,
            consumer_group_id: Some(consumer),
            source_agent_id: None,
            task_id: None,
            dispatch_id: None,
            material_id: None,
            target: InteractionTarget::Leader,
            holder_group_id: None,
            route: InteractionRoute::Direct,
            priority: InteractionPriority::Normal,
            title: "secret".into(),
            facts: Vec::new(),
            schema: json!({}),
            ttl_secs: 1,
            expires_at: Clock::now_utc(),
            on_timeout: TimeoutPolicy::Expire,
            action: None,
            status: InteractionStatus::Resolved,
            discuss: false,
            redacted_payload: None,
            secret_digests: BTreeMap::new(),
            secret_burned: false,
            note: None,
            resolved_by: None,
            created_at: Clock::now_utc(),
            updated_at: Clock::now_utc(),
            resolved_at: None,
        };
        assert!(may_consume(&item, source));
        assert!(may_consume(&item, consumer));
        assert!(!may_consume(&item, GroupId::new()));
    }
}
