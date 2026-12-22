use super::*;

pub async fn execute_org(c: &Client, as_json: bool) -> Result {
    let data = c.get("org").await?;
    if as_json {
        return Ok(data);
    }
    Ok(json!(format_org(&data)))
}

pub async fn execute_identity(c: &Client, as_json: bool) -> Result {
    let data = c.get("identity").await?;
    if as_json {
        return Ok(data);
    }
    Ok(json!(format_identity(&data)))
}

fn format_seats(group: &Value) -> String {
    let Some(agents) = group["agents"].as_array() else {
        return "empty".into();
    };
    if agents.is_empty() {
        return "empty".into();
    }
    agents
        .iter()
        .filter_map(|a| {
            let name = a["name"].as_str()?;
            let suffix = if a["role"].as_str() == Some("leader") {
                "(L)"
            } else {
                ""
            };
            Some(format!("{name}{suffix}"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn push_line(lines: &mut Vec<String>, omitted: &mut usize, line: String) {
    if lines.len() < 28 {
        lines.push(line);
    } else {
        *omitted += 1;
    }
}

pub fn format_org(data: &Value) -> String {
    let display = data["principal"]["display"].as_str().unwrap_or("hanyuanxi");
    let tag = data["principal"]["tag"]
        .as_str()
        .unwrap_or("hanyuanxi#human");
    let sec_id = data["secretary_group_id"].as_str();
    let groups = data["groups"].as_array().cloned().unwrap_or_default();
    let mut lines = vec![format!("Principal: {display} ({tag})")];
    let mut omitted = 0usize;
    if let Some(sec) = groups
        .iter()
        .find(|g| g["id"].as_str().is_some() && g["id"].as_str() == sec_id)
    {
        let title = sec["title"].as_str().unwrap_or("Secretary");
        push_line(
            &mut lines,
            &mut omitted,
            format!("Secretary: {title} [{}]", format_seats(sec)),
        );
    }
    for group in groups
        .iter()
        .filter(|g| g["parent_group_id"].is_null() && g["id"].as_str() != sec_id)
    {
        let title = group["title"].as_str().unwrap_or("Untitled");
        push_line(
            &mut lines,
            &mut omitted,
            format!("L1 {title} [{}]", format_seats(group)),
        );
        let gid = group["id"].as_str();
        for child in groups.iter().filter(|g| {
            g["parent_group_id"].as_str().is_some() && g["parent_group_id"].as_str() == gid
        }) {
            let ctitle = child["title"].as_str().unwrap_or("Untitled");
            push_line(
                &mut lines,
                &mut omitted,
                format!("  L2 {ctitle} [{}]", format_seats(child)),
            );
        }
    }
    if omitted > 0 {
        lines.push(format!("... (+{omitted} more groups)"));
    }
    lines.join("\n")
}

pub fn format_identity(data: &Value) -> String {
    if data["kind"].as_str() == Some("human") {
        let display = data["display"].as_str().unwrap_or("hanyuanxi");
        let tag = data["tag"].as_str().unwrap_or("hanyuanxi#human");
        return format!("human: {display} ({tag})");
    }
    let name = data["name"].as_str().unwrap_or("unknown");
    let tag = data["tag"].as_str().unwrap_or("");
    let role = data["role"].as_str().unwrap_or("worker");
    let group_title = data["group_title"].as_str().unwrap_or("");
    let group_id = data["group_id"].as_str().unwrap_or("");
    let tags = data["tags"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    if tags.is_empty() {
        format!("agent: {name} ({tag}) · role={role} · group={group_title} ({group_id})")
    } else {
        format!(
            "agent: {name} ({tag}) · role={role} · tags={tags} · group={group_title} ({group_id})"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn org_tree_formats_compactly() {
        let sec = json!({
            "id": "sec-1", "title": "Secretary", "parent_group_id": null,
            "agents": [{"name": "Leader", "role": "leader"}]
        });
        let g1 = json!({
            "id": "g-1", "title": "Workshop", "parent_group_id": null,
            "agents": [{"name": "Leader", "role": "leader"}, {"name": "p67-identity", "role": "worker"}]
        });
        let g2 = json!({
            "id": "g-2", "title": "Subtask", "parent_group_id": "g-1",
            "agents": [{"name": "Scout", "role": "leader"}]
        });
        let payload = json!({
            "principal": {"handle": "hanyuanxi", "tag": "hanyuanxi#human", "display": "hanyuanxi"},
            "secretary_group_id": "sec-1",
            "groups": [sec, g1, g2]
        });
        let text = format_org(&payload);
        assert!(text.lines().count() < 30);
        assert!(text.contains("Principal: hanyuanxi (hanyuanxi#human)"));
        assert!(text.contains("Secretary: Secretary [Leader(L)]"));
        assert!(text.contains("L1 Workshop [Leader(L), p67-identity]"));
        assert!(text.contains("  L2 Subtask [Scout(L)]"));
    }

    #[test]
    fn identity_formats_human_and_agent() {
        let human = format_identity(&json!({
            "kind": "human",
            "handle": "hanyuanxi",
            "tag": "hanyuanxi#human",
            "display": "hanyuanxi"
        }));
        assert_eq!(human, "human: hanyuanxi (hanyuanxi#human)");

        let agent = format_identity(&json!({
            "kind": "agent",
            "agent_id": "a-1",
            "group_id": "g-1",
            "name": "p67-identity",
            "tag": "p67-identity#agent",
            "role": "worker",
            "tags": ["system:worker"],
            "group_title": "Workshop"
        }));
        assert!(agent.contains("agent: p67-identity (p67-identity#agent)"));
        assert!(agent.contains("role=worker"));
        assert!(agent.contains("group=Workshop (g-1)"));
    }
}
