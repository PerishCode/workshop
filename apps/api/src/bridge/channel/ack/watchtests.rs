use super::{LIVE_TITLE, spawn_post_admit, watchdog::*};
use crate::App;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicI64, Ordering};
use std::{sync::Arc, time::Duration};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::sync::{Mutex, broadcast};
use workshop_core::*;
use workshop_store::{
    Store,
    channel::live::{self, LiveStatus},
};

static TEST_SLOT: AtomicI64 = AtomicI64::new(0);

struct Fixture {
    _dir: tempfile::TempDir,
    app: App,
    channel_id: ChannelId,
    group_id: GroupId,
    agent_id: AgentId,
    lease_id: LeaseId,
    ingress_id: IngressId,
    base: OffsetDateTime,
}

fn j<T: DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}

fn rfc(ts: OffsetDateTime) -> String {
    ts.format(&Rfc3339).unwrap()
}

fn secs(n: i64) -> time::Duration {
    time::Duration::seconds(n)
}

fn stage(label: &str, state: &str, at: &str) -> LiveStageEntry {
    LiveStageEntry {
        label: label.into(),
        state: state.into(),
        at: at.into(),
        detail: None,
        eta: None,
    }
}

fn make_ingress(
    id: IngressId,
    cid: ChannelId,
    status: IngressStatus,
    posted: Vec<GroupId>,
    routes: Vec<RouteId>,
    at: OffsetDateTime,
) -> IngressEvent {
    j(json!({
        "id": id, "channel_id": cid, "external_id": format!("om_{id}"), "chat_id": "oc_chat",
        "chat_type": "group", "root_id": null, "parent_id": null, "anchor_key": "oc_chat:root",
        "sender_id": "ou_sender", "sender_name": "Tester", "sender_type": "user", "mentions": [],
        "mentioned_bot": true, "direct_bot_reply": false, "text": "check status",
        "raw_event_type": "im.message.receive_v1", "msg_type": "text",
        "matched_route_ids": routes, "posted_group_ids": posted, "status": status, "created_at": rfc(at),
    }))
}

fn make_route(cid: ChannelId, gid: GroupId, aid: Option<AgentId>, at: &str) -> ChannelRoute {
    j(json!({
        "id": RouteId::new(), "channel_id": cid, "chat_filter": ChatFilter::Any, "chat_ids": [],
        "sender_ids": [], "require_mention": false, "target_group_id": gid, "target_agent_id": aid,
        "feed_mode": FeedMode::PostAndWake, "ack_onit": true, "live_status": true,
        "allow_wake": true, "burst_window_ms": 0, "enabled": true, "created_at": at, "updated_at": at,
    }))
}

fn make_agent(db: &mut Store, gid: GroupId, name: &str, at: &str) -> (AgentId, LeaseId) {
    let (aid, lid) = (AgentId::new(), LeaseId::new());
    let agent: Agent = j(json!({
        "id": aid, "group_id": gid, "name": name, "harness": HarnessKind::Codex,
        "tier": "standard", "model": "test-model", "effort": "medium", "worktree_path": null,
        "branch": null, "active_lease": null, "turn_state": TurnState::Completed, "created_at": at,
    }));
    let lease: Lease = j(json!({
        "id": lid, "agent_id": aid, "group_id": gid, "generation": 1,
        "harness": HarnessKind::Codex, "model": "test-model", "token_hash": "test",
        "thread_ref": null, "active": true, "started_at": at, "ended_at": null,
    }));
    db.create_agent(&agent).unwrap();
    db.issue_lease(lease).unwrap();
    (aid, lid)
}

fn save_live(db: &Store, iid: IngressId, cid: ChannelId, gid: GroupId, mid: &str, at: &str) {
    let entry = stage("Received", "active", at);
    live::save_live_status(db, iid, cid, Some(gid), "oc_chat", mid, &[entry], false).unwrap();
    live::set_live_updated_at(db, iid, at).unwrap();
}

fn make_group(db: &Store, gid: GroupId, title: &str, at: &str) {
    let g: Group = j(json!({
        "id": gid, "title": title, "leader_agent_id": null,
        "status": GroupStatus::Active, "created_at": at, "updated_at": at,
    }));
    db.create_group(&g).unwrap();
}

fn setup() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Store::open(dir.path().join("workshop.db")).unwrap();
    let slot = TEST_SLOT.fetch_add(1, Ordering::Relaxed);
    let base =
        OffsetDateTime::parse("2026-12-23T06:00:00Z", &Rfc3339).unwrap() + secs(slot * 17 * 60);
    let at = rfc(base);
    let (gid, cid, iid) = (GroupId::new(), ChannelId::new(), IngressId::new());
    make_group(&db, gid, "Secretary", &at);
    let (aid, lid) = make_agent(&mut db, gid, "Leader", &at);
    let mut group = db.get_group(gid).unwrap().unwrap();
    group.leader_agent_id = Some(aid);
    db.update_group(&group).unwrap();
    let sec = SecretaryConfig {
        group_id: Some(gid),
        ..Default::default()
    };
    db.save_secretary_config(&sec).unwrap();
    let ch: Channel = j(json!({
        "id": cid, "name": "test-channel", "kind": ChannelKind::Feishu,
        "mode": ChannelMode::IngressAndDelivery, "status": ChannelStatus::Connected,
        "delivery_policy": DeliveryPolicy::SecretaryOnly, "footer_mode": FooterMode::CardOnly,
        "app_id": null, "bot_open_id": null, "admin_open_id": null, "has_credentials": false,
        "credential_hint": null, "last_event_at": null, "last_error": null,
        "created_at": at, "updated_at": at, "alert_agent_id": aid,
    }));
    db.save_channel(&ch).unwrap();
    let ev = make_ingress(iid, cid, IngressStatus::Woke, vec![gid], vec![], base);
    db.record_ingress(&ev).unwrap();
    save_live(&db, iid, cid, gid, &format!("om_{iid}"), &at);
    let mut cfg = crate::config::Config {
        runtime: None,
        dir: dir.path().to_path_buf(),
        bind: "127.0.0.1:0".parse().unwrap(),
        host: "localhost".into(),
        web: None,
        inbox_timeout: Duration::from_secs(60),
    };
    let bridge = crate::bridge::Runtime::new(&mut cfg);
    let upgrade = crate::upgrade::Upgrade::new(&cfg);
    let quota = Arc::new(crate::routes::dashboard::quota::QuotaCache::new(false));
    let app = Arc::new(crate::Context {
        db: Mutex::new(db),
        bus: broadcast::channel(64).0,
        operations: Default::default(),
        prompts: Default::default(),
        inbox: Default::default(),
        bridge,
        browser: Default::default(),
        gui: Default::default(),
        upgrade,
        quota,
        read_limit: Default::default(),
        config: cfg,
    });
    Fixture {
        _dir: dir,
        app,
        channel_id: cid,
        group_id: gid,
        agent_id: aid,
        lease_id: lid,
        ingress_id: iid,
        base,
    }
}

fn add_turn(db: &Store, gid: GroupId, aid: AgentId, lid: LeaseId, st: TurnState, at: &str) {
    let t: Turn = j(json!({
        "id": TurnId::new(), "group_id": gid, "agent_id": aid, "lease_id": lid,
        "template_id": null, "harness": HarnessKind::Codex, "model": "test-model",
        "state": st, "origin": TurnOrigin::Human,
        "usage": {"input": 0, "output": 0, "cached": 0, "total": 0},
        "started_at": at, "ended_at": null,
    }));
    db.create_turn(&t).unwrap();
}

async fn live_of(f: &Fixture, id: IngressId) -> LiveStatus {
    live::get_live_status(&*f.app.db.lock().await, id)
        .unwrap()
        .unwrap()
}

async fn deliveries(f: &Fixture) -> Vec<ChannelDelivery> {
    let db = f.app.db.lock().await;
    db.list_channel_deliveries_including_ephemeral(Some(f.channel_id))
        .unwrap()
}

async fn posts(f: &Fixture) -> Vec<Post> {
    f.app.db.lock().await.list_posts(f.group_id, 0).unwrap()
}

fn seed_live(
    db: &Store,
    f: &Fixture,
    st: IngressStatus,
    mid: &str,
    t: OffsetDateTime,
) -> IngressId {
    let id = IngressId::new();
    let ev = make_ingress(id, f.channel_id, st, vec![], vec![], t);
    db.record_ingress(&ev).unwrap();
    save_live(db, id, f.channel_id, f.group_id, mid, &rfc(f.base));
    id
}

async fn add_f_turn(f: &Fixture, st: TurnState) {
    add_turn(
        &*f.app.db.lock().await,
        f.group_id,
        f.agent_id,
        f.lease_id,
        st,
        &rfc(f.base),
    );
}

#[tokio::test]
async fn active_work_keepalive_sequence_cap_and_fallback_close() {
    let f = setup();
    add_f_turn(&f, TurnState::Streaming).await;
    tick_at(&f.app, f.base + secs(59)).await;
    assert_eq!(live_of(&f, f.ingress_id).await.stages.len(), 1);
    assert!(deliveries(&f).await.is_empty());
    tick_at(&f.app, f.base + secs(60)).await;
    assert_eq!(keepalive_count(&live_of(&f, f.ingress_id).await), 1);
    let d0 = &deliveries(&f).await[0];
    assert_eq!(d0.delivery_kind, DeliveryKind::EphemeralStatus);
    assert!(d0.idempotency_key.ends_with(":keepalive:1"));
    tick_at(&f.app, f.base + secs(120)).await;
    assert_eq!(keepalive_count(&live_of(&f, f.ingress_id).await), 2);
    tick_at(&f.app, f.base + secs(180)).await;
    let mid = live_of(&f, f.ingress_id).await;
    assert_eq!(
        (keepalive_count(&mid), has_fallback(&mid), mid.closed),
        (2, false, false)
    );
    assert_eq!(deliveries(&f).await.len(), 2);
    tick_at(&f.app, f.base + secs(300)).await;
    let fin = live_of(&f, f.ingress_id).await;
    assert!(has_fallback(&fin) && fin.closed);
    let dels = deliveries(&f).await;
    assert_eq!(dels.len(), 3);
    assert!(dels[2].idempotency_key.ends_with(":fallback"));
    assert_eq!(posts(&f).await.len(), 1);
    tick_at(&f.app, f.base + secs(360)).await;
    assert_eq!((deliveries(&f).await.len(), posts(&f).await.len()), (3, 1));
}

#[test]
fn evaluate_after_max_keepalives_transitions_to_fallback() {
    let base = OffsetDateTime::parse("2026-12-23T06:00:00Z", &Rfc3339).unwrap();
    let at = rfc(base);
    let stages = vec![
        stage("r", "active", &at),
        stage("k1", KEEPALIVE_STATE, &at),
        stage("k2", KEEPALIVE_STATE, &at),
    ];
    let status = LiveStatus {
        ingress_id: IngressId::new(),
        channel_id: ChannelId::new(),
        group_id: Some(GroupId::new()),
        chat_id: "oc_chat".into(),
        slot_key: "oc_chat".into(),
        message_id: "om_msg".into(),
        stages,
        closed: false,
        updated_at: at.clone(),
    };
    assert_eq!(keepalive_count(&status), MAX_KEEPALIVES);
    let now = base + secs(180);
    let d = evaluate(EvalInput {
        status: &status,
        active_work: true,
        pending_interaction: false,
        now,
    });
    assert!(matches!(d, Decision::Fallback { .. }));
    let mut fb_stages = status.stages;
    fb_stages.push(stage("fallback", FALLBACK_STATE, &at));
    let card = render_status_card("fallback", &fb_stages, true, now);
    assert_eq!(card["header"]["title"]["content"], LIVE_TITLE);
    assert_eq!(card["header"]["template"], "orange");
    assert!(card.to_string().contains("当前进度") && !card.to_string().contains("Live status"));
}

#[tokio::test]
async fn failed_turn_triggers_single_fallback_and_closes() {
    let f = setup();
    add_f_turn(&f, TurnState::Failed).await;
    tick_at(&f.app, f.base + secs(180)).await;
    let live = live_of(&f, f.ingress_id).await;
    assert!(has_fallback(&live) && live.closed);
    let (del, ps) = (deliveries(&f).await, posts(&f).await);
    assert_eq!(del.len(), 1);
    assert_eq!(del[0].delivery_kind, DeliveryKind::EphemeralStatus);
    assert!(del[0].idempotency_key.ends_with(":fallback"));
    assert_eq!(ps.len(), 1);
    assert_eq!(ps[0].system_event.as_deref(), Some("internal_alert"));
    assert!(ps[0].woke_agent_ids.contains(&f.agent_id));
    tick_at(&f.app, f.base + secs(240)).await;
    assert_eq!((deliveries(&f).await.len(), posts(&f).await.len()), (1, 1));
}

#[tokio::test]
async fn pending_interaction_exempts_idle_card() {
    let f = setup();
    let (at, expires) = (rfc(f.base), rfc(f.base + secs(600)));
    let item: Interaction = j(json!({
        "id": InteractionId::new(), "source_group_id": f.group_id, "source_agent_id": f.agent_id,
        "task_id": null, "material_id": null, "target": InteractionTarget::Operator,
        "holder_group_id": null, "route": InteractionRoute::Escalate,
        "priority": InteractionPriority::Normal, "title": "Approve", "facts": [], "schema": {},
        "ttl_secs": 600, "expires_at": expires, "on_timeout": TimeoutPolicy::Escalate,
        "action": null, "status": InteractionStatus::Pending, "redacted_payload": null,
        "note": null, "resolved_by": null, "created_at": at, "updated_at": at,
    }));
    f.app.db.lock().await.create_interaction(&item).unwrap();
    tick_at(&f.app, f.base + secs(360)).await;
    let live = live_of(&f, f.ingress_id).await;
    assert!(!has_fallback(&live) && !live.closed);
    assert!(deliveries(&f).await.is_empty() && posts(&f).await.is_empty());
}

#[tokio::test]
async fn unrelated_task_and_deputy_turn_do_not_keep_card_active() {
    let f = setup();
    let at = rfc(f.base);
    {
        let mut db = f.app.db.lock().await;
        let task: Task = j(json!({
            "id": TaskId::new(), "group_id": f.group_id, "kind": TaskKind::Implement,
            "assignee_agent_id": f.agent_id, "issuer_agent_id": null, "status": TaskStatus::Open,
            "repair_budget": 1, "repair_count": 0, "title": "Unrelated", "summary": null,
            "material_ids": [], "verdict": null, "created_at": at, "updated_at": at,
        }));
        db.create_task(&task).unwrap();
        let (dep_id, dep_lease) = make_agent(&mut db, f.group_id, "Deputy", &at);
        add_turn(
            &db,
            f.group_id,
            dep_id,
            dep_lease,
            TurnState::Streaming,
            &at,
        );
    }
    tick_at(&f.app, f.base + secs(60)).await;
    assert_eq!(keepalive_count(&live_of(&f, f.ingress_id).await), 0);
    assert!(deliveries(&f).await.is_empty());
    tick_at(&f.app, f.base + secs(180)).await;
    let live = live_of(&f, f.ingress_id).await;
    assert!(has_fallback(&live) && live.closed);
}

#[tokio::test]
async fn linked_dispatch_and_handler_route_keep_card_active() {
    let f = setup();
    let (at, spec_id, route_ing) = (rfc(f.base), GroupId::new(), IngressId::new());
    let (route_base, route_at) = (f.base + secs(180), rfc(f.base + secs(180)));
    {
        let mut db = f.app.db.lock().await;
        make_group(&db, spec_id, "Specialist", &at);
        let dispatch: Dispatch = j(json!({
            "id": DispatchId::new(), "target_group_id": spec_id, "summary": "Investigate",
            "body": "check logs", "source_ingress_id": f.ingress_id, "material_ids": [],
            "trigger": DispatchTrigger::Immediate, "auto_deliver": true, "wake_target": true,
            "status": DispatchStatus::Queued, "note": null, "delivered_post_id": null,
            "created_at": at, "updated_at": at,
        }));
        db.create_dispatch(&dispatch).unwrap();
        let (spec_agent, spec_lease) = make_agent(&mut db, spec_id, "Spec", &at);
        add_turn(
            &db,
            spec_id,
            spec_agent,
            spec_lease,
            TurnState::Streaming,
            &at,
        );
        let route = make_route(f.channel_id, spec_id, Some(spec_agent), &route_at);
        db.save_channel_route(&route).unwrap();
        let ev = make_ingress(
            route_ing,
            f.channel_id,
            IngressStatus::Woke,
            vec![spec_id],
            vec![route.id],
            route_base,
        );
        db.record_ingress(&ev).unwrap();
        save_live(
            &db,
            route_ing,
            f.channel_id,
            spec_id,
            &format!("om_{route_ing}"),
            &route_at,
        );
    }
    tick_at(&f.app, f.base + secs(60)).await;
    assert_eq!(keepalive_count(&live_of(&f, f.ingress_id).await), 1);
    tick_at(&f.app, route_base + secs(60)).await;
    assert_eq!(keepalive_count(&live_of(&f, route_ing).await), 1);
}

#[tokio::test]
async fn orphan_and_non_waking_sweep_closes_silently() {
    let f = setup();
    let at = rfc(f.base);
    let non_waking = [
        IngressStatus::QuotaShed,
        IngressStatus::CircuitBlocked,
        IngressStatus::Quarantined,
        IngressStatus::Handled0Token,
        IngressStatus::AlertFolded,
        IngressStatus::DroppedSilent,
    ];
    let missing_id = IngressId::new();
    let (ids, empty_id, inflight_id) = {
        let db = f.app.db.lock().await;
        save_live(&db, missing_id, f.channel_id, f.group_id, "om_m", &at);
        let ids: Vec<_> = non_waking
            .iter()
            .enumerate()
            .map(|(i, s)| seed_live(&db, &f, *s, &format!("om_nw_{i}"), f.base))
            .collect();
        let empty = seed_live(&db, &f, IngressStatus::Woke, "om_e", f.base);
        let inflight = seed_live(&db, &f, IngressStatus::Recorded, "om_i", f.base + secs(10));
        (ids, empty, inflight)
    };
    let c = reconcile_orphans(&*f.app.db.lock().await, f.base + secs(16));
    assert_eq!(c, non_waking.len() + 2);
    assert!(live_of(&f, missing_id).await.closed && live_of(&f, empty_id).await.closed);
    for id in ids {
        assert!(live_of(&f, id).await.closed);
    }
    assert!(!live_of(&f, inflight_id).await.closed && !live_of(&f, f.ingress_id).await.closed);
    assert!(deliveries(&f).await.is_empty());
    let s = seed_live(
        &*f.app.db.lock().await,
        &f,
        IngressStatus::QuotaShed,
        "om_t",
        f.base,
    );
    tick_at(&f.app, f.base + secs(120)).await;
    assert!(live_of(&f, s).await.closed && deliveries(&f).await.is_empty());
}

#[tokio::test]
async fn spawn_post_admit_skips_empty_posted_and_direct_reply() {
    let f = setup();
    let ch = f
        .app
        .db
        .lock()
        .await
        .get_channel(f.channel_id)
        .unwrap()
        .unwrap();
    let route = make_route(f.channel_id, f.group_id, None, &rfc(f.base));
    let mk = |p, r| {
        make_ingress(
            IngressId::new(),
            f.channel_id,
            IngressStatus::Woke,
            p,
            r,
            f.base,
        )
    };
    let (empty_ev, mut direct_ev) = (
        mk(vec![], vec![route.id]),
        mk(vec![f.group_id], vec![route.id]),
    );
    direct_ev.direct_bot_reply = true;
    spawn_post_admit(&f.app, &ch, &empty_ev, &[route.clone()]);
    spawn_post_admit(&f.app, &ch, &direct_ev, &[route]);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(deliveries(&f).await.is_empty());
}
