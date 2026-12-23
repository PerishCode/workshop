use super::*;
use std::fs;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Method {
    #[value(name = "GET", alias = "get")]
    Get,
    #[value(name = "POST", alias = "post")]
    Post,
    #[value(name = "PUT", alias = "put")]
    Put,
    #[value(name = "PATCH", alias = "patch")]
    Patch,
    #[value(name = "DELETE", alias = "delete")]
    Delete,
}

impl Method {
    pub(super) fn wire(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

#[derive(Subcommand)]
pub enum Broker {
    Rules {
        #[command(flatten)]
        target: Target,
    },
    Audits {
        #[command(flatten)]
        target: Target,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    Call {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_enum)]
        method: Method,
        #[arg(long)]
        path: String,
        #[arg(long = "query", value_name = "K=V")]
        query: Vec<String>,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long, conflicts_with = "body")]
        body_file: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
        #[arg(long = "scope", value_name = "SCOPE")]
        scopes: Vec<String>,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long = "as", value_enum, default_value_t = office::Actor::Bot)]
        actor: office::Actor,
    },
}

pub(super) fn parse_query(items: &[String]) -> Result<Vec<(String, String)>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some((k, v)) = item.split_once('=') else {
            return Err(format!("invalid --query entry (expected k=v): {item}").into());
        };
        if k.trim().is_empty() {
            return Err(format!("empty query key in --query: {item}").into());
        }
        out.push((k.to_string(), v.to_string()));
    }
    Ok(out)
}

pub(super) fn parse_body(inline: Option<&str>, file: Option<&str>) -> Result<Option<Value>> {
    let raw = match (inline, file) {
        (Some(text), None) => text.to_string(),
        (None, Some(path)) if path == "-" => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
            text
        }
        (None, Some(path)) => fs::read_to_string(path)?,
        (None, None) => return Ok(None),
        _ => return Err("pass at most one of --body or --body-file".into()),
    };
    Ok(Some(serde_json::from_str(&raw)?))
}

pub async fn execute(c: &Client, cmd: &Broker) -> Result {
    match cmd {
        Broker::Rules { target } => {
            let id = resolve_optional(c, target).await?;
            c.get(&format!("channels/{id}/broker/rules")).await
        }
        Broker::Audits { target, limit } => {
            let id = resolve_optional(c, target).await?;
            c.get(&format!("channels/{id}/broker/audits?limit={limit}"))
                .await
        }
        Broker::Call {
            target,
            method,
            path,
            query,
            body,
            body_file,
            idempotency_key,
            scopes,
            reason,
            actor,
        } => {
            let id = resolve_optional(c, target).await?;
            let pairs = parse_query(query)?;
            let parsed_body = parse_body(body.as_deref(), body_file.as_deref())?;
            let mut map = serde_json::Map::new();
            map.insert("method".into(), json!(method.wire()));
            map.insert("path".into(), json!(path));
            if *actor == office::Actor::User {
                map.insert("actor_kind".into(), json!(actor.wire()));
            }
            if !pairs.is_empty() {
                map.insert("query".into(), json!(pairs));
            }
            if let Some(val) = parsed_body {
                map.insert("body".into(), val);
            }
            if let Some(key) = idempotency_key {
                map.insert("idempotency_key".into(), json!(key));
            }
            if let Some(text) = reason {
                map.insert("reason".into(), json!(text));
            }
            if !scopes.is_empty() {
                map.insert("granted_scopes".into(), json!(scopes));
            }
            c.post(&format!("channels/{id}/broker"), Value::Object(map))
                .await
        }
    }
}
