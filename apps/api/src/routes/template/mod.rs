use super::*;

pub(crate) mod probe;
pub mod provider;
pub(crate) mod secret;

pub async fn list(State(app): State<App>, _mode: Mode) -> Api {
    let db = app.db.lock().await;
    Ok(Json(json!({"templates": db.list_templates()?})))
}

#[derive(Deserialize)]
pub struct Create {
    name: String,
    harness: HarnessKind,
    #[serde(default = "default_tier")]
    tier: Tier,
    model: String,
    #[serde(default = "default_effort")]
    effort: Effort,
    #[serde(default)]
    description: String,
    #[serde(default, alias = "primer")]
    context: String,
    #[serde(default)]
    provider_id: Option<ProviderId>,
    #[serde(default)]
    provider: Option<String>,
}

fn default_tier() -> Tier {
    Tier::Standard
}

fn default_effort() -> Effort {
    Effort::Medium
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<Create>,
) -> Api<(StatusCode, Json<Value>)> {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    input
        .harness
        .validate_model(&input.model)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.into()))?;
    let provider_id = provider::resolve(
        &db,
        input.provider_id,
        input.provider.as_deref(),
        input.harness,
    )?;
    let now = Clock::now_utc();
    let template = Template {
        id: TemplateId::new(),
        name: input.name,
        harness: input.harness,
        tier: input.tier,
        model: input.model,
        effort: input.effort,
        description: input.description,
        context: input.context,
        builtin: false,
        provider_id,
        created_at: now,
        updated_at: now,
    };
    db.create_template(&template)?;
    app.emit(&db, None, EventPayload::TemplateChanged(template.clone()))?;
    Ok((StatusCode::CREATED, Json(json!({"template": template}))))
}

pub(crate) fn missing_opt<T>() -> Option<Option<T>> {
    None
}

pub(crate) fn present_opt<'de, D, T>(d: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Ok(Some(Option::deserialize(d)?))
}

#[derive(Deserialize)]
pub struct Patch {
    name: Option<String>,
    harness: Option<HarnessKind>,
    tier: Option<Tier>,
    model: Option<String>,
    effort: Option<Effort>,
    description: Option<String>,
    #[serde(default, alias = "primer")]
    context: Option<String>,
    #[serde(default = "missing_opt", deserialize_with = "present_opt")]
    provider_id: Option<Option<ProviderId>>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    clear_provider: bool,
}

pub async fn patch(
    State(app): State<App>,
    mode: Mode,
    Path(id): Path<TemplateId>,
    Json(input): Json<Patch>,
) -> Api {
    let db = app.db.lock().await;
    let caller = mode.secretary_leader(&db)?;
    let mut item = db.get_template(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if caller.is_some() && item.builtin {
        return Err(Failure(
            StatusCode::FORBIDDEN,
            "cannot modify built-in template".into(),
        ));
    }
    if let Some(name) = input.name {
        item.name = name;
    }
    if let Some(harness) = input.harness {
        item.harness = harness;
    }
    if let Some(tier) = input.tier {
        item.tier = tier;
    }
    if let Some(model) = input.model {
        item.model = model;
    }
    item.harness
        .validate_model(&item.model)
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.into()))?;
    if let Some(effort) = input.effort {
        item.effort = effort;
    }
    if let Some(description) = input.description {
        item.description = description;
    }
    if let Some(context) = input.context {
        item.context = context;
    }
    if input.clear_provider || matches!(input.provider_id, Some(None)) {
        item.provider_id = None;
    } else if let Some(Some(pid)) = input.provider_id {
        item.provider_id = provider::resolve(&db, Some(pid), None, item.harness)?;
    } else if input.provider.is_some() {
        item.provider_id = provider::resolve(&db, None, input.provider.as_deref(), item.harness)?;
    } else if let Some(pid) = item.provider_id {
        provider::resolve(&db, Some(pid), None, item.harness)?;
    }
    item.updated_at = Clock::now_utc();
    db.update_template(&item)?;
    app.emit(&db, None, EventPayload::TemplateChanged(item.clone()))?;
    Ok(Json(json!({"template": item})))
}

pub async fn remove(State(app): State<App>, mode: Mode, Path(id): Path<TemplateId>) -> Api {
    let db = app.db.lock().await;
    mode.secretary_leader(&db)?;
    let item = db.get_template(id)?.ok_or(StatusCode::NOT_FOUND)?;
    if item.builtin {
        return Err(Failure(
            StatusCode::CONFLICT,
            "cannot delete built-in template".into(),
        ));
    }
    db.delete_template(id)?;
    app.emit(&db, None, EventPayload::TemplateDeleted { template_id: id })?;
    Ok(Json(json!({"deleted": true})))
}
