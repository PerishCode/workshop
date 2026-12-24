use super::super::*;
use super::secret;

pub async fn list(State(app): State<App>, _mode: Mode) -> Api {
    let db = app.db.lock().await;
    Ok(Json(json!({"providers": db.list_providers()?})))
}

#[derive(Deserialize)]
pub struct Create {
    name: String,
    #[serde(default = "default_harness")]
    harness: HarnessKind,
    base_url: String,
    #[serde(default)]
    wire_api: WireApi,
    api_key: String,
}

fn default_harness() -> HarnessKind {
    HarnessKind::Codex
}

pub(crate) fn validate_harness(harness: HarnessKind, wire_api: WireApi) -> Api<()> {
    if !matches!(harness, HarnessKind::Codex | HarnessKind::Pi)
        || harness == HarnessKind::Codex && wire_api == WireApi::Anthropic
    {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "unsupported provider harness or wire_api".into(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_name(raw: &str) -> Api<String> {
    let name = raw.trim().to_string();
    if name.is_empty() {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "provider name required".into(),
        ));
    }
    Ok(name)
}

pub(crate) fn validate_base_url(raw: &str) -> Api<String> {
    let url = raw.trim().to_string();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(rest) = rest else {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "base_url must start with http:// or https://".into(),
        ));
    };
    if rest.is_empty() || rest.starts_with('/') || url.chars().any(char::is_whitespace) {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "invalid provider base_url".into(),
        ));
    }
    Ok(url)
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<Create>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    let name = validate_name(&input.name)?;
    validate_harness(input.harness, input.wire_api)?;
    let base_url = validate_base_url(&input.base_url)?;
    let key = input.api_key.trim();
    if key.is_empty() {
        return Err(Failure(StatusCode::BAD_REQUEST, "api_key required".into()));
    }
    if db.find_provider(&name)?.is_some() {
        return Err(Failure(
            StatusCode::CONFLICT,
            "provider name already exists".into(),
        ));
    }
    let id = ProviderId::new();
    let hint = secret::set(&app.config.dir, id, key)?;
    let now = Clock::now_utc();
    let item = Provider {
        id,
        name,
        harness: input.harness,
        base_url,
        wire_api: input.wire_api,
        has_api_key: true,
        api_key_hint: hint,
        created_at: now,
        updated_at: now,
    };
    if let Err(err) = db.create_provider(&item) {
        let _ = secret::remove(&app.config.dir, id);
        return Err(err.into());
    }
    app.emit(&db, None, EventPayload::ProviderChanged(item.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"provider": item}))))
}

#[derive(Deserialize)]
pub struct Patch {
    name: Option<String>,
    harness: Option<HarnessKind>,
    base_url: Option<String>,
    wire_api: Option<WireApi>,
    api_key: Option<String>,
}

fn ensure_unused(db: &Store, id: ProviderId) -> Api<()> {
    let used = db.templates_using_provider(id)?;
    if used.is_empty() {
        return Ok(());
    }
    let names = used
        .iter()
        .map(|tpl| tpl.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Err(Failure(
        StatusCode::CONFLICT,
        format!("provider is in use by templates: {names}"),
    ))
}

pub async fn patch(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<ProviderId>,
    Json(input): Json<Patch>,
) -> Api {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    let mut item = db.get_provider(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if let Some(raw) = input.name {
        let name = validate_name(&raw)?;
        if let Some(other) = db.find_provider(&name)?
            && other.id != id
        {
            return Err(Failure(
                StatusCode::CONFLICT,
                "provider name already exists".into(),
            ));
        }
        item.name = name;
    }
    if let Some(harness) = input.harness {
        validate_harness(harness, input.wire_api.unwrap_or(item.wire_api))?;
        if harness != item.harness {
            ensure_unused(&db, id)?;
        }
        item.harness = harness;
    }
    if let Some(raw) = input.base_url {
        item.base_url = validate_base_url(&raw)?;
    }
    if let Some(wire_api) = input.wire_api {
        validate_harness(item.harness, wire_api)?;
        item.wire_api = wire_api;
    }
    if let Some(raw) = input.api_key {
        let hint = secret::set(&app.config.dir, id, &raw)?;
        item.has_api_key = true;
        item.api_key_hint = hint;
    }
    item.updated_at = Clock::now_utc();
    db.update_provider(&item)?;
    app.emit(&db, None, EventPayload::ProviderChanged(item.clone()))?;
    Ok(Json(json!({"provider": item})))
}

pub async fn remove(State(app): State<App>, mode: Mode, Path(id): Path<ProviderId>) -> Api {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    db.get_provider(id)?.ok_or(StatusCode::NOT_FOUND)?;
    ensure_unused(&db, id)?;
    db.delete_provider(id)?;
    secret::remove(&app.config.dir, id)?;
    app.emit(&db, None, EventPayload::ProviderDeleted { provider_id: id })?;
    Ok(Json(json!({"deleted": true})))
}

pub(crate) fn resolve(
    db: &Store,
    id: Option<ProviderId>,
    raw: Option<&str>,
    harness: HarnessKind,
) -> Api<Option<ProviderId>> {
    let provider = match (id, raw) {
        (Some(pid), _) => db
            .get_provider(pid)?
            .ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "unknown provider".into()))?,
        (None, Some(value)) => {
            let found = match value.trim().parse::<ProviderId>() {
                Ok(pid) => db.get_provider(pid)?,
                Err(_) => db.find_provider(value.trim())?,
            };
            found.ok_or_else(|| Failure(StatusCode::BAD_REQUEST, "unknown provider".into()))?
        }
        (None, None) => return Ok(None),
    };
    if provider.harness != harness {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "provider harness mismatch".into(),
        ));
    }
    Ok(Some(provider.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_pi_and_rejects_other_harnesses() {
        assert!(validate_harness(HarnessKind::Pi, WireApi::Chat).is_ok());
        assert!(validate_harness(HarnessKind::Pi, WireApi::Responses).is_ok());
        assert!(validate_harness(HarnessKind::Pi, WireApi::Anthropic).is_ok());
        assert!(validate_harness(HarnessKind::Codex, WireApi::Anthropic).is_err());
        assert!(validate_harness(HarnessKind::Antigravity, WireApi::Chat).is_err());
    }
}
