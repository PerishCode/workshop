use super::*;

#[derive(Subcommand)]
pub enum People {
    Set {
        handle: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        nickname: Option<String>,
        #[arg(long)]
        clear_nickname: bool,
        #[arg(long)]
        pronoun: Option<String>,
        #[arg(long)]
        role: Option<String>,
        #[arg(long = "domain")]
        domains: Vec<String>,
        #[arg(long = "add-domain")]
        add_domains: Vec<String>,
        #[arg(long)]
        clear_domains: bool,
        #[arg(long = "scope-note")]
        collaboration_scope: Option<String>,
        #[arg(long)]
        feishu_open_id: Option<String>,
        #[arg(long)]
        feishu_p2p_chat_id: Option<String>,
        #[arg(long)]
        forgejo: Option<String>,
        #[arg(long)]
        github: Option<String>,
        #[arg(long)]
        email: Option<String>,
        #[arg(long, value_parser = ["inferred", "verified"])]
        trust: Option<String>,
        #[arg(long, conflicts_with = "trust")]
        inferred: bool,
    },
    List {
        #[arg(long)]
        domain: Option<String>,
        #[arg(short = 'q', long)]
        query: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        before: Option<String>,
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        full: bool,
    },
    Show {
        key: String,
    },
    Remove {
        handle: String,
    },
}

pub async fn execute(c: &Client, command: &People) -> Result {
    match command {
        People::Set {
            handle,
            name,
            nickname,
            clear_nickname,
            pronoun,
            role,
            domains,
            add_domains,
            clear_domains,
            collaboration_scope,
            feishu_open_id,
            feishu_p2p_chat_id,
            forgejo,
            github,
            email,
            trust,
            inferred,
        } => {
            let body = build_set_body(
                name,
                nickname,
                *clear_nickname,
                pronoun,
                role,
                domains,
                add_domains,
                *clear_domains,
                collaboration_scope,
                feishu_open_id,
                feishu_p2p_chat_id,
                forgejo,
                github,
                email,
                trust,
                *inferred,
            );
            c.put(&format!("people/{handle}"), body).await
        }
        People::List {
            domain,
            query,
            limit,
            before,
            after,
            full,
        } => {
            let mut p = Vec::new();
            if let Some(v) = domain {
                p.push(format!("domain={v}"));
            }
            if let Some(v) = query {
                p.push(format!("q={v}"));
            }
            if let Some(v) = limit {
                p.push(format!("limit={v}"));
            }
            if let Some(v) = before {
                p.push(format!("before={v}"));
            }
            if let Some(v) = after {
                p.push(format!("after={v}"));
            }
            if *full {
                p.push("full=true".into());
            }
            let query = if p.is_empty() {
                String::new()
            } else {
                format!("?{}", p.join("&"))
            };
            c.get(&format!("people{query}")).await
        }
        People::Show { key } => c.get(&format!("people/{key}")).await,
        People::Remove { handle } => c.delete(&format!("people/{handle}")).await,
    }
}

fn build_set_body(
    name: &Option<String>,
    nickname: &Option<String>,
    clear_nickname: bool,
    pronoun: &Option<String>,
    role: &Option<String>,
    domains: &[String],
    add_domains: &[String],
    clear_domains: bool,
    collaboration_scope: &Option<String>,
    feishu_open_id: &Option<String>,
    feishu_p2p_chat_id: &Option<String>,
    forgejo: &Option<String>,
    github: &Option<String>,
    email: &Option<String>,
    trust: &Option<String>,
    inferred: bool,
) -> serde_json::Value {
    let wire_trust = if inferred {
        "inferred"
    } else {
        trust.as_deref().unwrap_or("verified")
    };
    let mut body = serde_json::Map::new();
    for (key, value) in [
        ("name", name),
        ("pronoun", pronoun),
        ("role", role),
        ("collaboration_scope", collaboration_scope),
        ("feishu_open_id", feishu_open_id),
        ("feishu_p2p_chat_id", feishu_p2p_chat_id),
        ("forgejo_login", forgejo),
        ("github_login", github),
        ("email", email),
    ] {
        if let Some(value) = value {
            body.insert(key.into(), json!(value));
        }
    }
    if clear_nickname {
        body.insert("clear_nickname".into(), json!(true));
    } else if let Some(value) = nickname {
        body.insert("nickname".into(), json!(value));
    }
    if !domains.is_empty() {
        body.insert("domains".into(), json!(domains));
    }
    body.insert("add_domains".into(), json!(add_domains));
    body.insert("clear_domains".into(), json!(clear_domains));
    body.insert("trust".into(), json!(wire_trust));
    serde_json::Value::Object(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_set_payload_handles_nickname_modes() {
        let none = build_set_body(
            &None,
            &None,
            false,
            &None,
            &None,
            &[],
            &[],
            false,
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
            false,
        );
        assert!(none.get("nickname").is_none());
        let ali = "ali".to_string();
        let present = build_set_body(
            &None,
            &Some(ali),
            false,
            &None,
            &None,
            &[],
            &[],
            false,
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
            false,
        );
        assert_eq!(present["nickname"], "ali");
        let cleared = build_set_body(
            &None,
            &None,
            true,
            &None,
            &None,
            &[],
            &[],
            false,
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
            false,
        );
        assert_eq!(cleared["clear_nickname"], true);
        assert!(cleared.get("nickname").is_none());
    }
}
