use crate::{auth::Mode, *};
use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;

fn clip(text: &str, max: usize) -> String {
    let mut out = text.chars().take(max).collect::<String>();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

#[derive(Default, Deserialize)]
pub struct SnapshotQuery {
    group: Option<String>,
}

pub async fn get(State(app): State<App>, mode: Mode, Query(query): Query<SnapshotQuery>) -> Api {
    let db = app.db.lock().await;
    if !matches!(mode, Mode::Operator) {
        mode.secretary_member(&db)?;
    }
    let step_budget = db.non_leaf_step_budget()?;
    let groups = db.list_groups()?;
    let selected = query.group.as_deref().and_then(|key| {
        key.parse::<GroupId>().ok().or_else(|| {
            groups
                .iter()
                .find(|group| group.title.eq_ignore_ascii_case(key))
                .map(|group| group.id)
        })
    });
    let groups = groups
        .into_iter()
        .filter(|group| selected.is_none_or(|id| id == group.id));
    let mut seats = Vec::new();
    let mut tasks = Vec::new();
    let mut unread = Vec::new();
    for group in groups {
        let agents = db.list_agents(group.id)?;
        seats.extend(agents.into_iter().filter(|agent| !agent.is_retired()).map(|agent| json!({"group_id":group.id,"name":agent.name,"state":agent.turn_state,"leader":agent.is_leader()})));
        let group_tasks = db.list_tasks(group.id)?;
        tasks.extend(group_tasks.into_iter().filter(|task| matches!(task.status, TaskStatus::Open | TaskStatus::Submitted)).map(|task| json!({"group_id":group.id,"id":task.id,"status":task.status,"title":task.title})));
        let posts = db.list_posts(group.id, 0)?;
        let context = crate::routes::board::interact::source_human_hint(&db, group.id)?;
        let mut summary = json!({
            "group_id":group.id,
            "max_seq":posts.last().map(|post|post.seq).unwrap_or(0),
            "tail":posts.iter().rev().take(3).map(|post| json!({"seq":post.seq,"body":clip(&post.body, 120)})).collect::<Vec<_>>(),
            "last_human_at": context["last_human_at"],
        });
        if context["human_newer_than_dispatch"]
            .as_bool()
            .unwrap_or(false)
            || context["recent_human_2h"].as_bool().unwrap_or(false)
        {
            summary["human_newer_than_dispatch"] = context["human_newer_than_dispatch"].clone();
            summary["latest_human_decision"] = context["latest_human_decision"].clone();
        }
        unread.push(summary);
    }
    let pending_interactions = db
        .list_interactions(Some(InteractionStatus::Pending), None, None, 20)?
        .len();
    let pending_dispatches = db
        .list_dispatches(Some(DispatchStatus::Queued), None, 20)?
        .len();
    drop(db);
    let Json(quota) = crate::routes::dashboard::quota::show(app).await?;
    Ok(Json(
        json!({"seats":seats,"tasks":tasks,"unread":unread,"pending_interactions":pending_interactions,"pending_dispatches":pending_dispatches,"non_leaf_step_budget":step_budget,"quota":quota["quota"]}),
    ))
}
