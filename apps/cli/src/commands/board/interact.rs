use super::super::*;
use super::validate;
use std::io::Write;
use std::process::Stdio;
use workshop_core::{REDACTED, extract_redacted, parse_path, secret_paths};

#[derive(Subcommand)]
pub enum Interact {
    #[command(
        after_help = "Put known context facts in --fact (read-only display). Use --options or --schema only for choices or defaulted parameters the recipient must decide."
    )]
    Create {
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(
            long,
            conflicts_with_all = ["schema_file", "options"],
            help = "JSON schema for decisions only (put read-only context in --fact)"
        )]
        schema: Option<String>,
        #[arg(
            long,
            value_name = "PATH",
            conflicts_with_all = ["schema", "options"],
            help = "Path to JSON schema for decisions only (put read-only context in --fact)"
        )]
        schema_file: Option<PathBuf>,
        #[arg(
            long,
            value_name = "CSV",
            conflicts_with_all = ["schema", "schema_file"],
            help = "Comma-separated decision options (builds required decision enum + optional note); omit with --schema for default approve/reject"
        )]
        options: Option<String>,
        #[arg(
            long = "fact",
            help = "Read-only context fact displayed alongside the decision card"
        )]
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
        #[arg(long)]
        material: Option<Uuid>,
        #[arg(long)]
        discuss: bool,
        #[arg(long)]
        dispatch_id: Option<Uuid>,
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
    Defer {
        id: Uuid,
        #[arg(long, allow_hyphen_values = true)]
        note: Option<String>,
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
    raw.to_string()
}

fn compact_facts(facts: &[String]) -> Vec<String> {
    facts.to_vec()
}

fn decision_schema(options: Vec<String>) -> Value {
    json!({
        "type": "object",
        "required": ["decision"],
        "properties": {
            "decision": {
                "type": "string",
                "enum": options
            },
            "note": {
                "type": "string"
            }
        }
    })
}

fn parse_options(raw: &str) -> std::result::Result<Vec<String>, String> {
    let mut items = Vec::new();
    for entry in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !items.iter().any(|existing: &String| existing == entry) {
            items.push(entry.to_string());
        }
    }
    if items.is_empty() {
        return Err("--options requires at least one non-empty option".into());
    }
    if items.len() > 4 {
        return Err("--options supports at most 4 choices".into());
    }
    if items.iter().any(|item| item.chars().count() > 40) {
        return Err("--options labels must be at most 40 characters".into());
    }
    Ok(items)
}

fn resolve_schema(
    schema: Option<&String>,
    schema_file: Option<&PathBuf>,
    options: Option<&String>,
    discuss: bool,
) -> Result {
    match (schema, schema_file, options) {
        (Some(_), _, Some(_)) | (_, Some(_), Some(_)) | (Some(_), Some(_), _) => {
            Err("--schema, --schema-file, and --options are mutually exclusive".into())
        }
        (Some(_), None, None) | (None, Some(_), None) => parse(schema, schema_file),
        (None, None, Some(raw)) => Ok(decision_schema(parse_options(raw)?)),
        (None, None, None) if discuss => {
            Ok(json!({"type":"object","properties":{"note":{"type":"string"}}}))
        }
        (None, None, None) => Ok(decision_schema(vec!["approve".into(), "reject".into()])),
    }
}

pub async fn execute(c: &Client, cmd: &Interact) -> Result {
    match cmd {
        Interact::Create {
            title,
            schema,
            schema_file,
            options,
            facts,
            target,
            route,
            priority,
            ttl_secs,
            on_timeout,
            task_id,
            action,
            group,
            material,
            discuss,
            dispatch_id,
        } => {
            let resolved = resolve_schema(
                schema.as_ref(),
                schema_file.as_ref(),
                options.as_ref(),
                *discuss,
            )?;
            validate::create(title, facts, &resolved)?;
            let mut body = json!({
                "title": compact_title(title),
                "schema": resolved,
                "facts": compact_facts(facts),
                "material_id": material,
                "discuss": discuss,
                "dispatch_id": dispatch_id,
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
        Interact::Defer { id, note } => {
            c.post(&format!("interactions/{id}/defer"), json!({"note": note}))
                .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_options_default_and_conflicts() {
        let custom = "opt_a, opt_b, opt_a, ".to_string();
        let want_custom = json!({
            "type": "object",
            "required": ["decision"],
            "properties": {
                "decision": {"type": "string", "enum": ["opt_a", "opt_b"]},
                "note": {"type": "string"}
            }
        });
        let want_default = json!({
            "type": "object",
            "required": ["decision"],
            "properties": {
                "decision": {"type": "string", "enum": ["approve", "reject"]},
                "note": {"type": "string"}
            }
        });
        assert_eq!(
            resolve_schema(None, None, Some(&custom), false).unwrap(),
            want_custom
        );
        assert_eq!(
            resolve_schema(None, None, None, false).unwrap(),
            want_default
        );
        let raw = r#"{"type":"object","properties":{"ok":{"type":"boolean"}}}"#.to_string();
        assert!(resolve_schema(Some(&raw), None, Some(&custom), false).is_err());
        let empty = " , , ".to_string();
        assert!(resolve_schema(None, None, Some(&empty), false).is_err());
        let many = "a,b,c,d,e,f,g".to_string();
        assert!(resolve_schema(None, None, Some(&many), false).is_err());
        let path = PathBuf::from("schema.json");
        assert!(resolve_schema(None, Some(&path), Some(&custom), false).is_err());
    }
}
