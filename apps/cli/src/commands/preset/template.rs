use super::*;
use serde_json::Map;

#[derive(Subcommand, Serialize)]
#[serde(untagged)]
pub enum Template {
    List,
    Create {
        #[arg(long)]
        name: String,
        #[arg(long)]
        harness: String,
        #[arg(long, default_value = "standard")]
        tier: String,
        #[arg(long)]
        model: String,
        #[arg(long, default_value = "medium")]
        effort: String,
        #[arg(long, default_value = "")]
        description: String,
        #[arg(long, alias = "primer", default_value = "")]
        context: String,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID")]
        provider: Option<String>,
    },
    Update {
        #[serde(skip)]
        #[arg(long, alias = "id", value_name = "NAME|UUID")]
        template: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        harness: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        effort: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        description: Option<String>,
        #[arg(long, alias = "primer")]
        context: Option<String>,
        #[serde(skip)]
        #[arg(long, value_name = "NAME|UUID", conflicts_with = "clear_provider")]
        provider: Option<String>,
        #[serde(skip)]
        #[arg(long)]
        clear_provider: bool,
    },
    Delete {
        #[serde(skip)]
        #[arg(long, alias = "id", value_name = "NAME|UUID")]
        template: String,
    },
}

pub async fn resolve_template(c: &Client, value: &str) -> Result<Uuid> {
    let trimmed = value.trim();
    if let Ok(id) = trimmed.parse::<Uuid>() {
        return Ok(id);
    }
    let data = c.get("templates").await?;
    let items = data["templates"]
        .as_array()
        .ok_or("invalid templates payload")?;
    let matches: Vec<Uuid> = items
        .iter()
        .filter(|item| item["name"].as_str() == Some(trimmed))
        .filter_map(|item| item["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    match matches.as_slice() {
        [id] => Ok(*id),
        [] => Err(format!("template not found: {trimmed}").into()),
        _ => Err(format!("template {trimmed} is ambiguous").into()),
    }
}

pub async fn execute(c: &Client, t: &Template) -> Result {
    match t {
        Template::List => c.get("templates").await,
        Template::Create { provider, .. } => {
            let mut body = json!(t);
            if let Some(raw) = provider.as_deref() {
                body["provider_id"] = json!(provider::resolve_provider(c, raw).await?);
            }
            c.post("templates", body).await
        }
        Template::Update {
            template,
            name,
            harness,
            tier,
            model,
            effort,
            description,
            context,
            provider,
            clear_provider,
        } => {
            let tid = resolve_template(c, template).await?;
            let mut body = Map::new();
            if let Some(v) = name {
                body.insert("name".into(), json!(v));
            }
            if let Some(v) = harness {
                body.insert("harness".into(), json!(v));
            }
            if let Some(v) = tier {
                body.insert("tier".into(), json!(v));
            }
            if let Some(v) = model {
                body.insert("model".into(), json!(v));
            }
            if let Some(v) = effort {
                body.insert("effort".into(), json!(v));
            }
            if let Some(v) = description {
                body.insert("description".into(), json!(v));
            }
            if let Some(v) = context {
                body.insert("context".into(), json!(v));
            }
            if *clear_provider {
                body.insert("provider_id".into(), Value::Null);
            } else if let Some(raw) = provider.as_deref() {
                let pid = provider::resolve_provider(c, raw).await?;
                body.insert("provider_id".into(), json!(pid));
            }
            c.patch(&format!("templates/{tid}"), Value::Object(body))
                .await
        }
        Template::Delete { template } => {
            let tid = resolve_template(c, template).await?;
            c.delete(&format!("templates/{tid}")).await
        }
    }
}
