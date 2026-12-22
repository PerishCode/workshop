use super::*;
use serde_json::Map;

#[derive(Subcommand)]
pub enum Provider {
    List,
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "codex")]
        harness: String,
        #[arg(long)]
        base_url: String,
        #[arg(long, default_value = "responses")]
        wire_api: String,
        #[arg(long, conflicts_with = "api_key_env")]
        api_key: Option<String>,
        #[arg(long, conflicts_with = "api_key")]
        api_key_env: Option<String>,
    },
    Update {
        #[arg(long, alias = "id", value_name = "NAME|UUID")]
        provider: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        harness: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        wire_api: Option<String>,
        #[arg(long, conflicts_with = "api_key_env")]
        api_key: Option<String>,
        #[arg(long, conflicts_with = "api_key")]
        api_key_env: Option<String>,
    },
    Delete {
        #[arg(long, alias = "id", value_name = "NAME|UUID")]
        provider: String,
    },
    Test {
        #[arg(long, alias = "id", value_name = "NAME|UUID")]
        provider: String,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        wire_api: Option<String>,
        #[arg(long)]
        timeout_secs: Option<u64>,
    },
}

fn resolve_key(
    api_key: Option<&str>,
    api_key_env: Option<&str>,
    required: bool,
) -> Result<Option<String>> {
    if let Some(raw) = api_key {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("api_key cannot be empty".into());
        }
        return Ok(Some(trimmed.to_string()));
    }
    if let Some(var) = api_key_env {
        let value =
            std::env::var(var).map_err(|_| format!("missing environment variable: {var}"))?;
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(format!("environment variable {var} is empty").into());
        }
        return Ok(Some(trimmed.to_string()));
    }
    if required {
        return Err("provide --api-key or --api-key-env".into());
    }
    Ok(None)
}

pub async fn resolve_provider(c: &Client, value: &str) -> Result<Uuid> {
    let trimmed = value.trim();
    if let Ok(id) = trimmed.parse::<Uuid>() {
        return Ok(id);
    }
    let data = c.get("providers").await?;
    let items = data["providers"]
        .as_array()
        .ok_or("invalid providers payload")?;
    let matches: Vec<Uuid> = items
        .iter()
        .filter(|item| item["name"].as_str() == Some(trimmed))
        .filter_map(|item| item["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    match matches.as_slice() {
        [id] => Ok(*id),
        [] => Err(format!("provider not found: {trimmed}").into()),
        _ => Err(format!("provider {trimmed} is ambiguous").into()),
    }
}

pub async fn execute(c: &Client, p: &Provider) -> Result {
    match p {
        Provider::List => c.get("providers").await,
        Provider::Create {
            name,
            harness,
            base_url,
            wire_api,
            api_key,
            api_key_env,
        } => {
            let key = resolve_key(api_key.as_deref(), api_key_env.as_deref(), true)?
                .ok_or("provide --api-key or --api-key-env")?;
            let body = json!({
                "name": name,
                "harness": harness,
                "base_url": base_url,
                "wire_api": wire_api,
                "api_key": key,
            });
            c.post("providers", body).await
        }
        Provider::Update {
            provider,
            name,
            harness,
            base_url,
            wire_api,
            api_key,
            api_key_env,
        } => {
            let pid = resolve_provider(c, provider).await?;
            let mut body = Map::new();
            if let Some(v) = name {
                body.insert("name".into(), json!(v));
            }
            if let Some(v) = harness {
                body.insert("harness".into(), json!(v));
            }
            if let Some(v) = base_url {
                body.insert("base_url".into(), json!(v));
            }
            if let Some(v) = wire_api {
                body.insert("wire_api".into(), json!(v));
            }
            if let Some(key) = resolve_key(api_key.as_deref(), api_key_env.as_deref(), false)? {
                body.insert("api_key".into(), json!(key));
            }
            c.patch(&format!("providers/{pid}"), Value::Object(body))
                .await
        }
        Provider::Delete { provider } => {
            let pid = resolve_provider(c, provider).await?;
            c.delete(&format!("providers/{pid}")).await
        }
        Provider::Test {
            provider,
            model,
            wire_api,
            timeout_secs,
        } => {
            let pid = resolve_provider(c, provider).await?;
            let mut body = Map::new();
            if let Some(v) = model {
                body.insert("model".into(), json!(v));
            }
            if let Some(v) = wire_api {
                body.insert("wire_api".into(), json!(v));
            }
            if let Some(v) = timeout_secs {
                body.insert("timeout_secs".into(), json!(v));
            }
            c.post(&format!("providers/{pid}/test"), Value::Object(body))
                .await
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Action, Cli, commands::Template};
    use clap::Parser;

    #[test]
    fn parses_provider_and_template_binding_flags() {
        let create = Cli::try_parse_from([
            "workshop",
            "provider",
            "create",
            "--name",
            "relay",
            "--base-url",
            "https://relay.example/v1",
            "--wire-api",
            "chat",
            "--api-key-env",
            "RELAY_KEY",
        ])
        .unwrap();
        assert!(matches!(create.cmd, Action::Provider(_)));

        let pi = Cli::try_parse_from([
            "workshop",
            "provider",
            "create",
            "--name",
            "pi",
            "--harness",
            "pi",
            "--base-url",
            "https://relay.example/v1",
            "--wire-api",
            "anthropic",
            "--api-key",
            "secret",
        ])
        .unwrap();
        assert!(matches!(pi.cmd, Action::Provider(_)));

        let conflict = Cli::try_parse_from([
            "workshop",
            "provider",
            "create",
            "--name",
            "relay",
            "--base-url",
            "https://relay.example/v1",
            "--api-key",
            "sk-1",
            "--api-key-env",
            "RELAY_KEY",
        ]);
        assert!(conflict.is_err());

        let tpl = Cli::try_parse_from([
            "workshop",
            "template",
            "update",
            "--template",
            "custom-codex",
            "--clear-provider",
        ])
        .unwrap();
        assert!(matches!(
            tpl.cmd,
            Action::Template(Template::Update {
                clear_provider: true,
                ..
            })
        ));

        let probe = Cli::try_parse_from([
            "workshop",
            "provider",
            "test",
            "--provider",
            "deepseek",
            "--model",
            "deepseek-flash",
            "--wire-api",
            "chat",
            "--timeout-secs",
            "10",
        ])
        .unwrap();
        assert!(matches!(
            probe.cmd,
            Action::Provider(super::Provider::Test { .. })
        ));
    }
}
