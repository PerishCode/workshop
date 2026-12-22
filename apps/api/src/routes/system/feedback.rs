use crate::{auth::Mode, routes::agent, *};
use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Anchor {
    pub scope: String,
    #[serde(default)]
    pub group_id: Option<GroupId>,
    #[serde(default)]
    pub group_title: String,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub agent_name: Option<String>,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub seq: Option<i64>,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub interaction_id: Option<String>,
    #[serde(default)]
    pub material_id: Option<String>,
    #[serde(default)]
    pub excerpt: Option<String>,
    pub route: String,
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub component: Option<String>,
    #[serde(default)]
    pub html: Option<String>,
    #[serde(default)]
    pub bounds: Option<String>,
    #[serde(default)]
    pub styles: Option<String>,
}

#[derive(Deserialize)]
pub struct Input {
    pub anchor: Anchor,
    pub comment: String,
    #[serde(default)]
    pub target_agent_id: Option<AgentId>,
    #[serde(default)]
    pub target_agent: Option<String>,
}

fn validate(input: &Input) -> Api<()> {
    if input.comment.trim().is_empty()
        || input.comment.chars().count() > 4000
        || input.anchor.scope.trim().is_empty()
    {
        return Err(Failure(
            StatusCode::BAD_REQUEST,
            "invalid feedback anchor or comment".into(),
        ));
    }
    Ok(())
}

fn template_name(db: &Store, secretary: &Group) -> Api<Option<String>> {
    for name in ["pi-light", "agy-light", "codex-light"] {
        if db.find_template(name)?.is_some() {
            return Ok(Some(name.into()));
        }
    }
    Ok(secretary
        .leader_agent_id
        .and_then(|id| db.get_agent(id).ok().flatten())
        .and_then(|a| a.template_id)
        .and_then(|id| db.get_template(id).ok().flatten())
        .map(|t| t.name))
}

fn has_tag(agents: &[Agent], tag: &str) -> Option<Agent> {
    agents
        .iter()
        .find(|a| a.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)))
        .cloned()
}

fn pick_seat(agents: Vec<Agent>) -> Option<Agent> {
    let active: Vec<Agent> = agents.into_iter().filter(|a| !a.is_retired()).collect();
    if let Some(a) = has_tag(&active, "domain:platform") {
        return Some(a);
    }
    if let Some(a) = active.iter().find(|a| {
        a.name.eq_ignore_ascii_case("forge") || a.name.eq_ignore_ascii_case("platform-sec")
    }) {
        return Some(a.clone());
    }
    if let Some(a) = has_tag(&active, "secretary:feedback-triage") {
        return Some(a);
    }
    if let Some(a) = active
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("feedback-triage"))
    {
        return Some(a.clone());
    }
    has_tag(&active, SYSTEM_LEADER)
}

fn explicit_seat(agents: Vec<Agent>, input: &Input) -> Api<Option<Agent>> {
    let name = input
        .target_agent
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let active: Vec<Agent> = agents.into_iter().filter(|a| !a.is_retired()).collect();
    let found = if let Some(id) = input.target_agent_id {
        active.into_iter().find(|a| a.id == id)
    } else if let Some(n) = name {
        active.into_iter().find(|a| a.name.eq_ignore_ascii_case(n))
    } else {
        return Ok(None);
    };
    found.map(Some).ok_or_else(|| {
        Failure(
            StatusCode::BAD_REQUEST,
            "target secretary agent not found".into(),
        )
    })
}

async fn triage_agent(app: &App, secretary: &Group) -> Api<Agent> {
    let existing = {
        let db = app.db.lock().await;
        pick_seat(db.list_agents(secretary.id)?)
    };
    if let Some(agent) = existing {
        return Ok(agent);
    }
    let agent = {
        let db = app.db.lock().await;
        let tags = vec!["secretary:feedback-triage".into()];
        let spec = agent::AgentSpec {
            name: "feedback-triage".into(),
            system_tag: SYSTEM_WORKER,
            tags,
            template_id: None,
            template: template_name(&db, secretary)?,
            provider_id: None,
            provider: None,
            harness: None,
            tier: None,
            model: None,
            effort: None,
            context: Some("You are the Secretary's dedicated contextual feedback triage worker. Investigate the reported anchor read-only, route clear single-group fixes via `workshop secretary dispatch` to the target group, and escalate to `@Leader` ONLY for cross-group or architectural trade-offs.".into()),
            cwd: None,
            repo_root: None,
            base_branch: None,
            fallback_default: false,
        };
        let agent = agent::build(&db, secretary.id, spec)?;
        db.create_agent(&agent)?;
        agent
    };
    let bound = agent::bind(app, agent).await?;
    Ok(bound.agent)
}

fn breadcrumb(anchor: &Anchor) -> String {
    let title = anchor.group_title.trim();
    let head = if title.is_empty() {
        "Global Workbench"
    } else {
        title
    };
    let mut parts = vec![head.to_string()];
    if let Some(comp) = anchor
        .component
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        parts.push(comp.to_string());
    }
    if let Some(agent) = anchor
        .agent_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        parts.push(agent.to_string());
    }
    if let Some(seq) = anchor.seq {
        parts.push(format!("#{seq}"));
    }
    parts.join(" › ")
}

fn push_field(lines: &mut Vec<String>, key: &str, value: Option<&str>) {
    if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
        lines.push(format!("- **{key}**: `{v}`"));
    }
}

fn evidence_body(trail: &str, comment: &str, anchor: &Anchor) -> String {
    let mut lines = vec![
        format!("# Feedback Evidence: {trail}"),
        String::new(),
        "## Comment".into(),
        comment.into(),
        String::new(),
        "## Context".into(),
    ];
    push_field(&mut lines, "scope", Some(&anchor.scope));
    push_field(&mut lines, "route", Some(&anchor.route));
    push_field(&mut lines, "group_title", Some(&anchor.group_title));
    let gid = anchor.group_id.map(|id| id.to_string());
    push_field(&mut lines, "group_id", gid.as_deref());
    push_field(&mut lines, "session_id", anchor.session_id.as_deref());
    push_field(&mut lines, "agent_name", anchor.agent_name.as_deref());
    push_field(&mut lines, "message_id", anchor.message_id.as_deref());
    let seq = anchor.seq.map(|n| n.to_string());
    push_field(&mut lines, "seq", seq.as_deref());
    push_field(&mut lines, "task_id", anchor.task_id.as_deref());
    push_field(
        &mut lines,
        "interaction_id",
        anchor.interaction_id.as_deref(),
    );
    push_field(&mut lines, "material_id", anchor.material_id.as_deref());
    push_field(&mut lines, "component", anchor.component.as_deref());
    push_field(&mut lines, "selector", anchor.selector.as_deref());
    push_field(&mut lines, "bounds", anchor.bounds.as_deref());
    push_field(&mut lines, "styles", anchor.styles.as_deref());
    push_field(&mut lines, "excerpt", anchor.excerpt.as_deref());
    if let Some(html) = anchor
        .html
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        lines.push(String::new());
        lines.push("## HTML".into());
        lines.push("```html".into());
        lines.push(html.into());
        lines.push("```".into());
    }
    lines.join("\n")
}

pub async fn create(
    State(app): State<App>,
    mode: Mode,
    Json(input): Json<Input>,
) -> Api<(StatusCode, Json<Value>)> {
    mode.operator()?;
    validate(&input)?;
    let secretary = {
        let db = app.db.lock().await;
        let id = db.get_secretary_config()?.group_id.ok_or_else(|| {
            Failure(
                StatusCode::CONFLICT,
                "secretary group is not configured".into(),
            )
        })?;
        db.get_group(id)?
            .filter(|group| !group.is_retired())
            .ok_or_else(|| Failure(StatusCode::CONFLICT, "secretary group is not active".into()))?
    };
    let triage = match {
        let db = app.db.lock().await;
        explicit_seat(db.list_agents(secretary.id)?, &input)?
    } {
        Some(agent) => agent,
        None => triage_agent(&app, &secretary).await?,
    };
    let mut parsed = input.anchor;
    if parsed.group_title.trim().is_empty() {
        parsed.group_title = "Global Workbench".into();
    }
    let trail = breadcrumb(&parsed);
    let comment = input.comment.trim();
    let anchor = serde_json::to_string_pretty(&parsed)
        .map_err(|error| Failure(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let title = format!(
        "[Feedback] {trail} — {}",
        comment.chars().take(36).collect::<String>()
    );
    let summary = format!(
        "Operator feedback\n\nComment:\n{comment}\n\nAnchor:\n{anchor}\n\nTriage protocol: investigate the anchor read-only, route a clear single-group fix with `workshop secretary dispatch`, and escalate to `@Leader` only for cross-group or architectural trade-offs."
    );
    let (material, task) = {
        let mut db = app.db.lock().await;
        let now = Clock::now_utc();
        let material = db.create_material(Material {
            id: MaterialId::new(),
            group_id: secretary.id,
            name: "ui-feedback".into(),
            version: 0,
            kind: MaterialKind::Evidence,
            content: evidence_body(&trail, comment, &parsed),
            author_agent_id: None,
            created_at: now,
        })?;
        app.emit(
            &db,
            Some(secretary.id),
            EventPayload::MaterialCreated(material.clone()),
        )?;
        let task = Task {
            id: TaskId::new(),
            group_id: secretary.id,
            kind: TaskKind::Investigate,
            assignee_agent_id: triage.id,
            issuer_agent_id: secretary.leader_agent_id.or(Some(triage.id)),
            status: TaskStatus::Open,
            repair_budget: 1,
            repair_count: 0,
            title,
            summary: Some(summary),
            material_ids: vec![material.id],
            verdict: None,
            item_id: None,
            parent_task_id: None,
            phase: TaskPhase::Queued,
            progress: None,
            status_note: None,
            steps: vec![],
            started_at: None,
            submitted_at: None,
            settled_at: None,
            created_at: now,
            updated_at: now,
        };
        db.create_task(&task)?;
        app.emit(
            &db,
            Some(secretary.id),
            EventPayload::TaskChanged(task.clone()),
        )?;
        (material, task)
    };
    let wake = format!(
        "Feedback triage task {}\nBreadcrumb: {trail}\nComment: {comment}\nEvidence Material: {} ({})\nAnchor:\n{anchor}\nInvestigate read-only and route only according to the triage protocol.",
        task.id, material.id, material.name
    );
    let post = {
        let mut db = app.db.lock().await;
        crate::routes::board::system_post(
            &app,
            &mut db,
            secretary.id,
            "feedback",
            wake.clone(),
            vec![],
            vec![triage.id],
            vec![material.id],
        )?
    };
    app.inbox.enqueue(
        triage.id,
        inbox::Item {
            group_id: secretary.id,
            seq: post.seq,
            author: "Feedback · Operator".into(),
            body: wake,
            queued_at: std::time::Instant::now(),
            task: Some(inbox::TaskNotice {
                id: task.id,
                kind: "investigate".into(),
                action: "assigned".into(),
                actor: "Operator".into(),
                title: task.title.clone(),
                detail: task.summary.clone(),
            }),
        },
        vec![(material.id, material.name)],
    );
    inbox::flush(&app, triage.id).await;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "task": task,
            "material_id": material.id,
            "agent_id": triage.id,
            "agent_name": triage.name,
            "secretary_group_id": secretary.id,
        })),
    ))
}
