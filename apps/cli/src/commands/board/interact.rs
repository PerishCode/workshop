use super::super::*;
use std::io::Write;
use std::process::Stdio;
use workshop_core::{REDACTED, extract_redacted, parse_path, secret_paths};

#[derive(Subcommand)]
pub enum Interact {
    Create {
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(
            long,
            conflicts_with = "schema_file",
            required_unless_present = "schema_file"
        )]
        schema: Option<String>,
        #[arg(long, value_name = "PATH")]
        schema_file: Option<PathBuf>,
        #[arg(long = "fact")]
        facts: Vec<String>,
        #[arg(long = "to", value_parser = ["leader", "secretary", "operator"])]
        target: Option<String>,
        #[arg(long, value_parser = ["escalate", "hierarchical", "direct"])]
        route: Option<String>,
        #[arg(long, value_parser = ["normal", "high", "critical"])]
        priority: Option<String>,
        #[arg(long = "ttl")]
        ttl_secs: Option<u64>,
        #[arg(long, value_parser = ["adopt_default", "escalate", "hold", "expire"])]
        on_timeout: Option<String>,
        #[arg(long = "task")]
        task_id: Option<Uuid>,
        #[arg(long)]
        action: Option<String>,
        #[arg(long)]
        group: Option<Uuid>,
    },
    List {
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        group: Option<Uuid>,
    },
    Show {
        id: Uuid,
    },
    Get {
        id: Uuid,
        #[arg(long)]
        path: Option<String>,
    },
    Exec {
        id: Uuid,
        #[arg(long = "env", value_name = "KEY=$.path")]
        envs: Vec<String>,
        #[arg(long, value_name = "$.path")]
        stdin: Option<String>,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    Resolve {
        id: Uuid,
        #[arg(
            long,
            conflicts_with = "payload_file",
            required_unless_present = "payload_file"
        )]
        payload: Option<String>,
        #[arg(long, value_name = "PATH")]
        payload_file: Option<PathBuf>,
        #[arg(long, allow_hyphen_values = true)]
        note: Option<String>,
    },
    Escalate {
        id: Uuid,
        #[arg(long, allow_hyphen_values = true)]
        note: Option<String>,
        #[arg(long)]
        default_patch: Option<String>,
    },
    Cancel {
        id: Uuid,
    },
}

fn parse(text: Option<&String>, file: Option<&PathBuf>) -> Result {
    let raw = match (text, file) {
        (Some(t), _) => t.clone(),
        (None, Some(f)) => fs::read_to_string(f)?,
        _ => return Err("missing JSON input".into()),
    };
    Ok(serde_json::from_str(&raw)?)
}

fn flatten(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn is_secret(schema: &Value, expr: &str) -> std::result::Result<bool, String> {
    let path = parse_path(expr)?;
    Ok(secret_paths(schema).iter().any(|s| path.starts_with(s)))
}

struct Binding {
    key: Option<String>,
    expr: String,
}

async fn exec(
    c: &Client,
    id: Uuid,
    envs: &[String],
    stdin: &Option<String>,
    cmd: &[String],
) -> Result {
    let shown = c.get(&format!("interactions/{id}")).await?;
    let item = &shown["interaction"];
    let schema = &item["schema"];
    let redacted = item["redacted_payload"].clone();
    let mut bindings = Vec::new();
    for spec in envs {
        let (key, expr) = spec.split_once('=').ok_or("--env expects KEY=$.path")?;
        bindings.push(Binding {
            key: Some(key.into()),
            expr: expr.into(),
        });
    }
    if let Some(expr) = stdin {
        bindings.push(Binding {
            key: None,
            expr: expr.clone(),
        });
    }
    let mut secret_exprs = Vec::new();
    for b in &bindings {
        if is_secret(schema, &b.expr)? && !secret_exprs.contains(&b.expr) {
            secret_exprs.push(b.expr.clone());
        }
    }
    let mut values = Value::Null;
    if !secret_exprs.is_empty() {
        let reply = c
            .post(
                &format!("interactions/{id}/consume-secrets"),
                json!({"paths": secret_exprs}),
            )
            .await?;
        values = reply["values"].clone();
    }
    let mut literals = Vec::new();
    let mut child = Command::new(&cmd[0]);
    child.args(&cmd[1..]);
    let mut input = None;
    for b in &bindings {
        let value = if secret_exprs.contains(&b.expr) {
            values[&b.expr].clone()
        } else {
            extract_redacted(schema, &redacted, Some(&b.expr))?
        };
        let text = flatten(&value);
        if secret_exprs.contains(&b.expr) && !text.is_empty() {
            literals.push(text.clone());
        }
        match &b.key {
            Some(key) => {
                child.env(key, text);
            }
            None => input = Some(text),
        }
    }
    child
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut running = child.spawn()?;
    if let (Some(text), Some(mut pipe)) = (input, running.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    let out = running.wait_with_output()?;
    let scrub = |bytes: &[u8]| {
        let mut text = String::from_utf8_lossy(bytes).into_owned();
        for lit in &literals {
            text = text.replace(lit.as_str(), REDACTED);
        }
        text
    };
    let mut stdout = std::io::stdout().lock();
    let written = stdout
        .write_all(scrub(&out.stdout).as_bytes())
        .and_then(|_| stdout.flush());
    if let Err(err) = written
        && err.kind() == std::io::ErrorKind::BrokenPipe
    {
        std::process::exit(0)
    }
    eprint!("{}", scrub(&out.stderr));
    std::process::exit(out.status.code().unwrap_or(1))
}

fn normalize(route: &str) -> &str {
    if route == "hierarchical" {
        "escalate"
    } else {
        route
    }
}

fn compact_title(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 60 {
        return raw.to_string();
    }
    let mut end = 59;
    while end > 0 && !chars[end - 1].is_whitespace() {
        end -= 1;
    }
    let end = if end < 20 { 59 } else { end - 1 };
    chars[..end].iter().collect::<String>() + "…"
}

fn compact_facts(facts: &[String]) -> Vec<String> {
    if facts.len() <= 3 {
        return facts.to_vec();
    }
    let mut out = facts[..2].to_vec();
    out.push(facts[2..].join(" "));
    out
}

pub async fn execute(c: &Client, cmd: &Interact) -> Result {
    match cmd {
        Interact::Create {
            title,
            schema,
            schema_file,
            facts,
            target,
            route,
            priority,
            ttl_secs,
            on_timeout,
            task_id,
            action,
            group,
        } => {
            let mut body = json!({
                "title": compact_title(title),
                "schema": parse(schema.as_ref(), schema_file.as_ref())?,
                "facts": compact_facts(facts),
            });
            let parsed: Option<Value> = action
                .as_ref()
                .map(|v| serde_json::from_str(v))
                .transpose()?;
            let optional = [
                ("target", target.as_ref().map(|v| json!(v))),
                ("route", route.as_deref().map(|v| json!(normalize(v)))),
                ("priority", priority.as_ref().map(|v| json!(v))),
                ("ttl_secs", ttl_secs.map(|v| json!(v))),
                ("on_timeout", on_timeout.as_ref().map(|v| json!(v))),
                ("task_id", task_id.map(|v| json!(v))),
                ("source_group_id", group.map(|v| json!(v))),
                ("action", parsed),
            ];
            for (key, value) in optional {
                body[key] = value.unwrap_or(Value::Null);
            }
            c.post("interactions", body).await
        }
        Interact::List {
            status,
            target,
            group,
        } => {
            let mut query = Vec::new();
            if let Some(v) = status {
                query.push(format!("status={v}"));
            }
            if let Some(v) = target {
                query.push(format!("target={v}"));
            }
            if let Some(v) = group {
                query.push(format!("group_id={v}"));
            }
            c.get(&format!("interactions?{}", query.join("&"))).await
        }
        Interact::Show { id } => c.get(&format!("interactions/{id}")).await,
        Interact::Get { id, path } => {
            let shown = c.get(&format!("interactions/{id}")).await?;
            let item = &shown["interaction"];
            let payload = item["redacted_payload"].clone();
            Ok(extract_redacted(
                &item["schema"],
                &payload,
                path.as_deref(),
            )?)
        }
        Interact::Exec {
            id,
            envs,
            stdin,
            cmd,
        } => exec(c, *id, envs, stdin, cmd).await,
        Interact::Resolve {
            id,
            payload,
            payload_file,
            note,
        } => {
            let mut body = json!({"payload": parse(payload.as_ref(), payload_file.as_ref())?});
            if let Some(note) = note {
                body["note"] = json!(note);
            }
            c.post(&format!("interactions/{id}/resolve"), body).await
        }
        Interact::Escalate {
            id,
            note,
            default_patch,
        } => {
            let mut body = json!({});
            if let Some(note) = note {
                body["note"] = json!(note);
            }
            if let Some(patch) = default_patch {
                body["default_patch"] = serde_json::from_str(patch)?;
            }
            c.post(&format!("interactions/{id}/escalate"), body).await
        }
        Interact::Cancel { id } => {
            c.post(&format!("interactions/{id}/cancel"), json!({}))
                .await
        }
    }
}
