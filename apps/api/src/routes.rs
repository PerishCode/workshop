use crate::{auth::Mode, bridge::RuntimeBridge, *};
use axum::{
    Router,
    extract::{Path, Query, State},
    routing::{get, patch, post},
};
use serde::Deserialize;
pub(crate) mod agent;
pub(crate) mod board;
pub(crate) mod channel;
pub(crate) mod dashboard;
pub(crate) mod group;
mod project;
mod system;

mod stream;
mod template;
mod workspace;

#[derive(Default, Deserialize)]
pub(crate) struct Since {
    #[serde(default)]
    pub(crate) since_seq: i64,
}
fn agent(db: &Store, id: GroupId, aid: AgentId) -> Api<Agent> {
    Ok(db
        .get_agent(aid)?
        .filter(|a| a.group_id == id)
        .ok_or(StatusCode::NOT_FOUND)?)
}
pub fn router(app: App) -> Router {
    let api = Router::new()
        .route("/health", get(system::health::health))
        .route("/org", get(system::org::org))
        .route("/identity", get(system::org::identity))
        .route("/local/open", post(system::open::open))
        .route(
            "/preferences",
            get(system::preferences::get).patch(system::preferences::patch),
        )
        .route(
            "/diagnostics/client",
            get(system::diagnostics::get).post(system::diagnostics::post),
        )
        .merge(channel::router())
        .route(
            "/charter",
            get(group::charter::get).patch(group::charter::patch),
        )
        .route("/daemon", get(system::health::daemon))
        .route(
            "/daemon/upgrade",
            post(system::health::upgrade).delete(system::health::cancel_upgrade),
        )
        .route("/harnesses", get(dashboard::harnesses))
        .route("/dashboard", get(dashboard::dashboard))
        .route("/quota", get(dashboard::quota))
        .route("/quota/refresh", post(dashboard::refresh))
        .route("/quota/snapshots", get(dashboard::quota::history))
        .merge(dashboard::alert::router())
        .merge(dashboard::telemetry::router())
        .merge(dashboard::timer::router())
        .route(
            "/people",
            get(project::people::list).post(project::people::create),
        )
        .route(
            "/people/{key}",
            get(project::people::show)
                .put(project::people::put)
                .patch(project::people::put)
                .delete(project::people::remove),
        )
        .route("/templates", get(template::list).post(template::create))
        .route(
            "/templates/{id}",
            patch(template::patch).delete(template::remove),
        )
        .route(
            "/providers",
            get(template::provider::list).post(template::provider::create),
        )
        .route(
            "/providers/{id}",
            patch(template::provider::patch).delete(template::provider::remove),
        )
        .route("/providers/{id}/test", post(template::probe::test))
        .route("/groups", get(group::list).post(group::create))
        .route("/groups/reorder", post(group::charter::reorder))
        .route("/groups/{id}", get(group::show).patch(group::pulse::patch))
        .route("/groups/{id}/prompt", get(group::charter::prompt))
        .route("/groups/{id}/retire", post(group::retire))
        .route("/groups/{id}/report", post(group::hierarchy::report))
        .route("/groups/{id}/hint", post(group::hint::update))
        .route(
            "/settings/secretary",
            get(group::secretary::get_config).patch(group::secretary::patch_config),
        )
        .route("/secretary/radar", get(group::secretary::radar))
        .route("/secretary/feedback", post(system::feedback::create))
        .route("/secretary/pulse", get(group::pulse::get))
        .route("/secretary/snapshot", get(system::snapshot::get))
        .route("/secretary/inspect", post(group::pulse::trigger_inspect))
        .route(
            "/secretary/inspections",
            get(group::pulse::list_inspections),
        )
        .route(
            "/secretary/dispatches",
            get(group::secretary::list_dispatches).post(group::secretary::create_dispatch),
        )
        .route(
            "/secretary/dispatches/{id}",
            patch(group::secretary::patch_dispatch),
        )
        .route(
            "/groups/{id}/wakes",
            get(group::wakes::list_wakes).post(group::wakes::create_wake),
        )
        .route(
            "/groups/{id}/wakes/{wid}",
            axum::routing::delete(group::wakes::cancel_wake),
        )
        .route(
            "/settings/hint",
            get(group::hint::get_config).patch(group::hint::patch_config),
        )
        .route(
            "/settings/feedback",
            get(group::signal::get_config).patch(group::signal::patch_config),
        )
        .route(
            "/signals",
            get(group::signal::list).post(group::signal::create),
        )
        .route("/signals/{id}", patch(group::signal::patch))
        .route(
            "/groups/{id}/project",
            get(project::show).patch(project::patch),
        )
        .route(
            "/groups/{id}/items",
            get(project::items).post(project::create_item),
        )
        .route(
            "/groups/{id}/items/{iid}",
            patch(project::update_item).delete(project::delete_item),
        )
        .route(
            "/groups/{id}/items/{iid}/verify",
            post(project::verify_item),
        )
        .route(
            "/groups/{id}/items/{iid}/integrate",
            post(project::integrate_item),
        )
        .route(
            "/groups/{id}/checkouts",
            get(project::checkouts).post(project::open_checkout),
        )
        .route(
            "/groups/{id}/checkouts/{cid}/finish",
            post(project::finish_checkout),
        )
        .route("/groups/{id}/turns", get(group::pulse::turns))
        .route("/groups/{id}/turns/{tid}", get(group::pulse::turn))
        .route("/groups/{id}/agents", get(agent::list).post(agent::spawn))
        .route("/groups/{id}/agents/prune", post(agent::prune::endpoint))
        .route("/groups/{id}/agents/{agent}/tags", patch(agent::tags))
        .route("/groups/{id}/agents/{aid}", patch(agent::rename::rename))
        .route("/groups/{id}/agents/{agent}/prompt", post(agent::prompt))
        .route("/groups/{id}/agents/{agent}/cancel", post(agent::cancel))
        .route("/groups/{id}/agents/{agent}/rebind", post(agent::rebind))
        .route("/groups/{id}/agents/{agent}/stop", post(agent::stop))
        .route("/groups/{id}/agents/{agent}/retire", post(agent::retire))
        .route("/groups/{id}/agents/{agent}/cursor", post(board::cursor))
        .route(
            "/groups/{id}/posts",
            get(group::pulse::posts).post(board::publish),
        )
        .route(
            "/groups/{id}/materials",
            get(board::materials).post(board::material),
        )
        .route("/groups/{id}/tasks", get(board::tasks).post(board::assign))
        .route("/groups/{id}/scouts/fanout", post(board::scout::fanout))
        .route(
            "/groups/{id}/tasks/{tid}/reopen",
            post(board::notify::reopen),
        )
        .route("/groups/{id}/tasks/{tid}/progress", post(board::progress))
        .route(
            "/groups/{id}/tasks/{tid}/transition",
            post(board::transition),
        )
        .route(
            "/interactions",
            get(system::page::interactions).post(board::interact::create),
        )
        .route("/interactions/{id}", get(board::interact::show))
        .route("/interactions/{id}/defer", post(board::interact::defer))
        .route("/materials/{id}", get(board::interact::material))
        .route("/interactions/{id}/resolve", post(board::flow::resolve))
        .route("/interactions/{id}/escalate", post(board::flow::escalate))
        .route("/interactions/{id}/cancel", post(board::interact::cancel))
        .route(
            "/interactions/{id}/consume-secrets",
            post(board::flow::consume),
        )
        .route("/workspace/doctor", post(workspace::doctor))
        .route("/workspace/check", post(workspace::check))
        .route("/workspace/finish", post(workspace::finish))
        .route("/workspace/push", post(workspace::push))
        .route("/workspace/cleanup/scan", post(workspace::scan))
        .route("/workspace/cleanup/plan", post(workspace::plan))
        .route("/workspace/cleanup/apply", post(workspace::apply))
        .route("/workspace/cleanup/retire", post(workspace::retire))
        .route("/events", get(stream::events))
        .route("/stream", get(stream::stream))
        .route("/browser/stream", get(stream::browser::stream))
        .route("/browser/status", get(stream::browser::status))
        .route("/browser/command", post(stream::browser::command))
        .route("/gui/stream", get(stream::gui::stream))
        .route("/gui/status", get(stream::gui::status))
        .route("/gui/command", post(stream::gui::command));
    Router::new()
        .nest("/api/v1", api.clone())
        .route("/api/secretary/feedback", post(system::feedback::create))
        .route("/api/local/open", post(system::open::open))
        .fallback(get(r#system::assets::serve))
        .layer(axum::middleware::from_fn_with_state(
            app.clone(),
            auth::guard,
        ))
        .with_state(app)
}
