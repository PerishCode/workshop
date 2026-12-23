use super::*;

#[derive(Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Materialkind {
    #[value(alias = "spec")]
    Brief,
    Diff,
    Report,
    Evidence,
    Log,
    Note,
}

impl Materialkind {
    fn slug(self) -> &'static str {
        match self {
            Self::Brief => "brief",
            Self::Diff => "diff",
            Self::Report => "report",
            Self::Evidence => "evidence",
            Self::Log => "log",
            Self::Note => "note",
        }
    }
}

#[derive(Subcommand)]
pub enum Material {
    List {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, value_enum)]
        kind: Option<Materialkind>,
        #[command(flatten)]
        page: group::PageArgs,
    },
    #[command(visible_alias = "get", alias = "read")]
    Show {
        #[arg(value_name = "ID|NAME", conflicts_with = "material")]
        target: Option<String>,
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", alias = "name", value_name = "ID|NAME")]
        material: Option<String>,
        #[arg(long)]
        version: Option<u32>,
        #[arg(long)]
        raw: bool,
    },
    Create {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long)]
        name: String,
        #[arg(long, value_enum)]
        kind: Materialkind,
        #[arg(
            long,
            conflicts_with = "content_file",
            required_unless_present = "content_file"
        )]
        content: Option<String>,
        #[arg(long, value_name = "PATH")]
        content_file: Option<PathBuf>,
        #[arg(
            long,
            alias = "author-agent-id",
            alias = "agent",
            env = "WORKSHOP_AGENT_ID",
            value_name = "NAME|UUID"
        )]
        author: Option<String>,
    },
}

fn summarize(item: &mut Value) {
    let Some(map) = item.as_object_mut() else {
        return;
    };
    if let Some(bytes) = map.remove("content").and_then(|v| match v {
        Value::String(s) => Some(s.len()),
        _ => None,
    }) {
        map.insert("content_bytes".into(), json!(bytes));
    }
}

fn match_materials(items: Vec<Value>, trimmed: &str) -> Vec<Value> {
    if let Ok(id) = trimmed.parse::<Uuid>() {
        let id_str = id.to_string();
        return items
            .into_iter()
            .filter(|item| item["id"].as_str() == Some(id_str.as_str()))
            .collect();
    }
    let exact: Vec<Value> = items
        .iter()
        .filter(|item| item["name"].as_str() == Some(trimmed))
        .cloned()
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    items
        .into_iter()
        .filter(|item| {
            item["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(trimmed))
        })
        .collect()
}

fn pick_material(items: Vec<Value>, key: &str, version: Option<u32>) -> Result<Value> {
    let trimmed = key.trim();
    let matched = match_materials(items, trimmed);
    if let Some(target) = version {
        return matched
            .into_iter()
            .find(|item| item["version"].as_u64() == Some(u64::from(target)))
            .ok_or_else(|| format!("material not found: {trimmed} v{target}").into());
    }
    matched
        .into_iter()
        .max_by_key(|item| item["version"].as_u64().unwrap_or(0))
        .ok_or_else(|| format!("material not found: {trimmed}").into())
}

fn material_output(found: Value, raw: bool) -> Value {
    if raw {
        return Value::String(found["content"].as_str().unwrap_or("").to_string());
    }
    json!({"material": found})
}

async fn list_materials(
    c: &Client,
    group: Uuid,
    name: Option<&str>,
    kind: Option<Materialkind>,
    page: &group::PageArgs,
) -> Result {
    let mut params = Vec::new();
    if let Some(target_name) = name {
        params.push(format!("name={target_name}"));
    }
    if let Some(target_kind) = kind {
        params.push(format!("kind={}", target_kind.slug()));
    }
    let mut reply = c
        .get(&page.path(&format!("groups/{group}/materials"), params))
        .await?;
    let Some(items) = reply["materials"].as_array_mut() else {
        return Ok(reply);
    };
    if let Some(target_name) = name {
        items.retain(|item| {
            item["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(target_name))
        });
    }
    if let Some(target_kind) = kind {
        let slug = target_kind.slug();
        items.retain(|item| item["kind"].as_str() == Some(slug));
    }
    if !page.full {
        for item in items.iter_mut() {
            summarize(item);
        }
    }
    Ok(reply)
}

pub(super) async fn show_material(
    c: &Client,
    group: Uuid,
    material: &str,
    version: Option<u32>,
    raw: bool,
) -> Result {
    if let Ok(id) = material.trim().parse::<Uuid>() {
        if let Ok(reply) = c.get(&format!("materials/{id}")).await {
            let found = reply.get("material").cloned().unwrap_or(reply);
            if found["id"].as_str() == Some(id.to_string().as_str())
                && (version.is_none() || found["version"].as_u64() == version.map(u64::from))
            {
                return Ok(material_output(found, raw));
            }
        }
    }
    let reply = c
        .get(&format!("groups/{group}/materials?full=true&limit=100"))
        .await?;
    let items = reply["materials"]
        .as_array()
        .cloned()
        .ok_or("missing materials list")?;
    let found = pick_material(items, material, version)?;
    if raw {
        return Ok(Value::String(
            found["content"].as_str().unwrap_or("").to_string(),
        ));
    }
    Ok(json!({"material": found}))
}

pub async fn execute(c: &Client, m: &Material) -> Result {
    match m {
        Material::List {
            group,
            name,
            kind,
            page,
        } => list_materials(c, *group, name.as_deref(), *kind, page).await,
        Material::Show {
            target,
            group,
            material,
            version,
            raw,
        } => {
            let key = target
                .as_deref()
                .or(material.as_deref())
                .ok_or("missing material (pass <ID|NAME> or --material <ID|NAME>)")?;
            show_material(c, *group, key, *version, *raw).await
        }
        Material::Create {
            group,
            name,
            kind,
            content,
            content_file,
            author,
        } => {
            let text = read_text(content.as_deref(), content_file.as_deref(), "content")?;
            let author_agent_id = resolve_opt_agent(c, *group, author.as_deref()).await?;
            let payload = json!({
                "name": name,
                "kind": kind,
                "content": text,
                "author_agent_id": author_agent_id,
            });
            c.post(&format!("groups/{group}/materials"), payload).await
        }
    }
}
