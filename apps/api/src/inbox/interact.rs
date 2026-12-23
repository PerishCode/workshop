use crate::routes::board::{
    hop::{holder_agent, next_hop, pending_body, receipt_body},
    vault,
};
use crate::*;
use std::time::Duration;
use workshop_core::{TimeoutPolicy, default_payload, split_secrets};

pub fn tick_interval() -> Duration {
    let ms = std::env::var("WORKSHOP_INTERACT_TICK_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(5000);
    Duration::from_millis(ms.max(10))
}

pub(crate) struct Wake {
    pub group_id: GroupId,
    pub agent_id: Option<AgentId>,
    pub event: &'static str,
    pub body: String,
}

pub(crate) async fn wake(app: &App, frame: Wake) {
    let mut db = app.db.lock().await;
    let live = frame
        .agent_id
        .and_then(|id| db.get_agent(id).ok().flatten())
        .filter(|a| a.active_lease.is_some() && !a.is_retired())
        .map(|a| a.id);
    let post = routes::board::system_post(
        app,
        &mut db,
        frame.group_id,
        frame.event,
        frame.body,
        Vec::new(),
        live.into_iter().collect(),
        Vec::new(),
    );
    let live_ingress = if frame.event == "interaction_pending" {
        workshop_store::channel::live::latest_open_live_for_group(&db, frame.group_id)
            .ok()
            .flatten()
            .map(|status| status.ingress_id)
    } else {
        None
    };
    drop(db);
    if let Some(ingress_id) = live_ingress {
        let owned = app.clone();
        tokio::spawn(async move {
            crate::bridge::channel::ack::advance_live(
                &owned,
                ingress_id,
                "Awaiting confirmation",
                None,
            )
            .await;
        });
    }
    let (Ok(post), Some(agent_id)) = (post, live) else {
        return;
    };
    app.inbox.enqueue(
        agent_id,
        inbox::Item {
            group_id: frame.group_id,
            seq: post.seq,
            author: "System".into(),
            body: post.body,
            queued_at: std::time::Instant::now(),
            task: None,
        },
        Vec::new(),
    );
    let owned = app.clone();
    tokio::spawn(async move {
        inbox::flush(&owned, agent_id).await;
    });
}

pub(crate) fn pending_wake(db: &Store, item: &Interaction) -> Option<Wake> {
    let (group_id, agent_id) = holder_agent(db, item).ok().flatten()?;
    Some(Wake {
        group_id,
        agent_id: Some(agent_id),
        event: "interaction_pending",
        body: pending_body(item),
    })
}

pub(crate) fn receipt_wake(item: &Interaction) -> Wake {
    Wake {
        group_id: item.source_group_id,
        agent_id: item.source_agent_id,
        event: "interaction_receipt",
        body: receipt_body(item),
    }
}

fn save(app: &App, db: &Store, item: &Interaction) {
    if db.update_interaction(item).is_ok() {
        let payload = EventPayload::InteractionChanged(item.clone());
        let _ = app.emit(db, Some(item.source_group_id), payload);
    }
}

fn hold(app: &App, db: &Store, mut item: Interaction, now: Clock) {
    item.status = InteractionStatus::Held;
    item.updated_at = now;
    if let Ok(Some(mut group)) = db.get_group(item.source_group_id) {
        group.hint_until_human = true;
        group.updated_at = now;
        if db.update_group(&group).is_ok() {
            let _ = app.emit(db, Some(group.id), EventPayload::GroupChanged(group));
        }
    }
    save(app, db, &item);
    if let Some(status) =
        workshop_store::channel::live::latest_open_live_for_group(db, item.source_group_id)
            .ok()
            .flatten()
    {
        let owned = app.clone();
        tokio::spawn(async move {
            crate::bridge::channel::ack::advance_live(
                &owned,
                status.ingress_id,
                "Awaiting confirmation",
                None,
            )
            .await;
        });
    }
}

fn adopt(app: &App, db: &Store, mut item: Interaction, now: Clock) -> Option<Wake> {
    let Some(payload) = default_payload(&item.schema) else {
        hold(app, db, item, now);
        return None;
    };
    let (redacted, _, digests) = split_secrets(&item.schema, &payload);
    item.status = InteractionStatus::AdoptedDefault;
    item.redacted_payload = Some(redacted);
    item.secret_digests = digests;
    item.resolved_by = Some("timeout:adopt_default".into());
    item.resolved_at = Some(now);
    item.updated_at = now;
    if let Some(InteractionAction::SettleTask { task_id, verdict }) = item.action.clone() {
        let _ = vault::settle(app, db, item.source_group_id, task_id, verdict);
    }
    save(app, db, &item);
    Some(receipt_wake(&item))
}

fn climb(app: &App, db: &Store, mut item: Interaction, now: Clock) -> Option<Wake> {
    let Ok(Some((target, holder))) = next_hop(db, &item) else {
        hold(app, db, item, now);
        return None;
    };
    item.target = target;
    item.holder_group_id = holder;
    item.expires_at = now + time::Duration::seconds(item.ttl_secs as i64);
    item.updated_at = now;
    save(app, db, &item);
    pending_wake(db, &item)
}

fn lapse(app: &App, db: &Store, mut item: Interaction, now: Clock) -> Option<Wake> {
    item.status = InteractionStatus::Expired;
    item.resolved_by = Some("timeout:expire".into());
    item.resolved_at = Some(now);
    item.updated_at = now;
    save(app, db, &item);
    Some(receipt_wake(&item))
}

fn settle_one(app: &App, db: &Store, item: Interaction, now: Clock) -> Option<Wake> {
    match item.on_timeout {
        TimeoutPolicy::AdoptDefault => adopt(app, db, item, now),
        TimeoutPolicy::Escalate => climb(app, db, item, now),
        TimeoutPolicy::Hold => {
            hold(app, db, item, now);
            None
        }
        TimeoutPolicy::Expire => lapse(app, db, item, now),
    }
}

fn burn_expired(app: &App, db: &Store, now: Clock) {
    let ids = db
        .purge_expired_interaction_secrets(now)
        .unwrap_or_default();
    for id in ids {
        let Ok(Some(mut item)) = db.get_interaction(id) else {
            continue;
        };
        item.secret_burned = true;
        item.updated_at = now;
        save(app, db, &item);
    }
}

pub async fn tick(app: &App) {
    if app.upgrade.draining().await {
        return;
    }
    let now = Clock::now_utc();
    let mut frames = Vec::new();
    {
        let db = app.db.lock().await;
        burn_expired(app, &db, now);
        let pending = db
            .list_interactions(Some(InteractionStatus::Pending), None, None, 500)
            .unwrap_or_default();
        for item in pending.into_iter().filter(|i| i.expires_at <= now) {
            frames.extend(settle_one(app, &db, item, now));
        }
    }
    for frame in frames {
        wake(app, frame).await;
    }
}
