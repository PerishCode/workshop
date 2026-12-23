use crate::*;
use std::{
    collections::HashMap,
    sync::Mutex as SyncMutex,
    time::{Duration, Instant},
};
use tokio::sync::watch;

mod coalesce;
mod format;
mod hint;
pub mod inspect;
pub mod interact;
mod retention;
use crate::routes::agent::prune;
pub mod secretary;
mod stall;

#[derive(Clone)]
pub struct TaskNotice {
    pub id: TaskId,
    pub kind: String,
    pub action: String,
    pub actor: String,
    pub title: String,
    pub detail: Option<String>,
}

pub struct Item {
    pub group_id: GroupId,
    pub seq: i64,
    pub author: String,
    pub body: String,
    pub queued_at: Instant,
    pub task: Option<TaskNotice>,
}

pub(super) struct Entry {
    pub item: Item,
    pub materials: Vec<(MaterialId, String)>,
}

struct Queue {
    items: Vec<Entry>,
    reminded: bool,
}

pub struct DrainedQueue {
    pub items: Vec<Item>,
    pub reminded: bool,
}

struct Overdue {
    agent_id: AgentId,
    group_id: GroupId,
    count: usize,
    oldest_seq: i64,
    waited_secs: u64,
    silent_secs: u64,
}

struct Snapshot {
    first_at: Instant,
    last_at: Instant,
    refs: Vec<(GroupId, i64)>,
}

#[derive(Default)]
struct InboxState {
    queues: HashMap<AgentId, Queue>,
    activity: HashMap<AgentId, Instant>,
    timers: HashMap<AgentId, u64>,
    seq: u64,
}

#[derive(Default)]
pub struct Inbox {
    state: SyncMutex<InboxState>,
}

impl Inbox {
    pub fn touch(&self, agent_id: AgentId) {
        self.state
            .lock()
            .unwrap()
            .activity
            .insert(agent_id, Instant::now());
    }

    pub fn enqueue(&self, agent_id: AgentId, item: Item, materials: Vec<(MaterialId, String)>) {
        let mut state = self.state.lock().unwrap();
        let entry = state.queues.entry(agent_id).or_insert_with(|| Queue {
            items: Vec::new(),
            reminded: false,
        });
        if item.seq > 0
            && entry
                .items
                .iter()
                .any(|e| e.item.group_id == item.group_id && e.item.seq == item.seq)
        {
            return;
        }
        entry.items.push(Entry { item, materials });
    }

    pub fn has_items(&self, agent_id: AgentId) -> bool {
        let state = self.state.lock().unwrap();
        state
            .queues
            .get(&agent_id)
            .is_some_and(|q| !q.items.is_empty())
    }

    pub fn drain_all(&self) -> HashMap<AgentId, DrainedQueue> {
        let mut state = self.state.lock().unwrap();
        state.activity.clear();
        state.timers.clear();
        let mut out = HashMap::new();
        for (id, queue) in state.queues.drain() {
            let items = format::into_handoff_items(queue.items);
            let drained = DrainedQueue {
                items,
                reminded: queue.reminded,
            };
            out.insert(id, drained);
        }
        out
    }

    pub fn restore_items(&self, agent_id: AgentId, items: Vec<Item>, reminded: bool) {
        let entries = items
            .into_iter()
            .map(|item| Entry {
                item,
                materials: Vec::new(),
            })
            .collect();
        self.restore(agent_id, entries, reminded);
    }

    pub fn queued_agents(&self) -> Vec<AgentId> {
        self.state
            .lock()
            .unwrap()
            .queues
            .iter()
            .filter(|(_, q)| !q.items.is_empty())
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn clear(&self, agent_id: AgentId) {
        let mut state = self.state.lock().unwrap();
        state.queues.remove(&agent_id);
        state.activity.remove(&agent_id);
        state.timers.remove(&agent_id);
    }

    fn snapshot(&self, agent_id: AgentId) -> Option<Snapshot> {
        let state = self.state.lock().unwrap();
        let queue = state.queues.get(&agent_id)?;
        let first = queue.items.first()?;
        let last = queue.items.last()?;
        let refs = queue
            .items
            .iter()
            .map(|e| (e.item.group_id, e.item.seq))
            .collect();
        Some(Snapshot {
            first_at: first.item.queued_at,
            last_at: last.item.queued_at,
            refs,
        })
    }

    fn arm_timer(&self, agent_id: AgentId) -> Option<u64> {
        let mut state = self.state.lock().unwrap();
        if state.timers.contains_key(&agent_id) {
            return None;
        }
        state.seq = state.seq.wrapping_add(1).max(1);
        let token = state.seq;
        state.timers.insert(agent_id, token);
        Some(token)
    }

    fn take_timer(&self, agent_id: AgentId, token: u64) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.timers.get(&agent_id) != Some(&token) {
            return false;
        }
        state.timers.remove(&agent_id);
        true
    }

    fn take(&self, agent_id: AgentId) -> Option<(Vec<Entry>, bool)> {
        let mut state = self.state.lock().unwrap();
        state.timers.remove(&agent_id);
        let queue = state.queues.remove(&agent_id)?;
        if queue.items.is_empty() {
            return None;
        }
        Some((queue.items, queue.reminded))
    }

    fn restore(&self, agent_id: AgentId, mut items: Vec<Entry>, reminded: bool) {
        if items.is_empty() {
            return;
        }
        let mut state = self.state.lock().unwrap();
        let entry = state.queues.entry(agent_id).or_insert_with(|| Queue {
            items: Vec::new(),
            reminded: false,
        });
        items.append(&mut entry.items);
        entry.items = items;
        entry.reminded |= reminded;
    }

    fn claim_overdue(
        &self,
        agent_id: AgentId,
        oldest_seq: i64,
        threshold: Duration,
    ) -> Option<Overdue> {
        let now = Instant::now();
        let mut state = self.state.lock().unwrap();
        let due = {
            let queue = state.queues.get(&agent_id)?;
            let due = check_overdue(&state.activity, agent_id, queue, now, threshold)?;
            (due.oldest_seq == oldest_seq).then_some(due)?
        };
        state.queues.get_mut(&agent_id)?.reminded = true;
        Some(due)
    }

    fn overdue_candidates(&self, threshold: Duration) -> Vec<Overdue> {
        let now = Instant::now();
        let state = self.state.lock().unwrap();
        state
            .queues
            .iter()
            .filter_map(|(&id, q)| check_overdue(&state.activity, id, q, now, threshold))
            .collect()
    }
}

fn check_overdue(
    activity: &HashMap<AgentId, Instant>,
    agent_id: AgentId,
    queue: &Queue,
    now: Instant,
    threshold: Duration,
) -> Option<Overdue> {
    let first = queue.items.first()?;
    let elapsed = now.saturating_duration_since(first.item.queued_at);
    if queue.reminded || elapsed < threshold {
        return None;
    }
    let last_seen = activity
        .get(&agent_id)
        .copied()
        .unwrap_or(first.item.queued_at);
    let silent = now.saturating_duration_since(last_seen);
    if silent < threshold {
        return None;
    }
    Some(Overdue {
        agent_id,
        group_id: first.item.group_id,
        count: queue.items.len(),
        oldest_seq: first.item.seq,
        waited_secs: elapsed.as_secs(),
        silent_secs: silent.as_secs(),
    })
}

pub fn idle(state: TurnState) -> bool {
    !matches!(
        state,
        TurnState::Accepted | TurnState::Started | TurnState::Streaming
    )
}

pub async fn settle_empty_queued(app: &App, agent_id: AgentId) {
    if app.inbox.has_items(agent_id) {
        return;
    }
    let db = app.db.lock().await;
    let Ok(Some(mut agent)) = db.get_agent(agent_id) else {
        return;
    };
    if agent.is_retired() || agent.turn_state != TurnState::Queued || app.inbox.has_items(agent_id)
    {
        return;
    }
    agent.turn_state = TurnState::Completed;
    if db.update_agent(&agent).is_ok() {
        let _ = app.emit(&db, Some(agent.group_id), EventPayload::AgentChanged(agent));
    }
}

pub async fn flush(app: &App, agent_id: AgentId) {
    flush_window(app, agent_id, coalesce::window()).await;
}

pub(super) async fn flush_window(app: &App, agent_id: AgentId, window: Duration) {
    if app.upgrade.draining().await {
        return;
    }
    if !app.inbox.has_items(agent_id) {
        settle_empty_queued(app, agent_id).await;
        return;
    }
    let (group_id, cursor, wait) = {
        let db = app.db.lock().await;
        let Ok(Some(agent)) = db.get_agent(agent_id) else {
            app.inbox.clear(agent_id);
            return;
        };
        if agent.active_lease.is_none() || agent.is_retired() {
            app.inbox.clear(agent_id);
            return;
        }
        if !idle(agent.turn_state) {
            return;
        }
        let cursor = db.get_cursor(agent_id).ok().flatten();
        let wait = coalesce::wait(app, &db, &agent, cursor.as_ref(), window);
        (agent.group_id, cursor, wait)
    };
    if let Some(wait) = wait {
        coalesce::schedule(app, agent_id, wait, window);
        return;
    }
    let Some((mut items, reminded)) = app.inbox.take(agent_id) else {
        return;
    };
    if let Some(cursor) = cursor {
        items.retain(|e| {
            e.item.group_id != group_id || e.item.seq <= 0 || e.item.seq > cursor.last_seq
        });
    }
    if items.is_empty() {
        settle_empty_queued(app, agent_id).await;
        return;
    }
    let delivery = format::format_delivery(&items);
    let Err(Failure(status, _)) =
        routes::agent::deliver_prompt(app, group_id, agent_id, delivery).await
    else {
        return;
    };
    if !matches!(status, StatusCode::CONFLICT | StatusCode::BAD_GATEWAY) {
        return;
    }
    let active = app
        .db
        .lock()
        .await
        .get_agent(agent_id)
        .ok()
        .flatten()
        .is_some_and(|a| a.active_lease.is_some() && !a.is_retired());
    if active {
        app.inbox.restore(agent_id, items, reminded);
    }
}

fn emit_reminder(app: &App, db: &mut Store, agent: &Agent, due: &Overdue) -> Api<()> {
    let detail = format!(
        "{} queued message(s) waiting {}s (oldest #{}, silent {}s)",
        due.count, due.waited_secs, due.oldest_seq, due.silent_secs
    );
    routes::board::system_post(
        app,
        db,
        due.group_id,
        "inbox_timeout",
        format!("[Inbox Timeout] @{} has {detail}", agent.name),
        vec![],
        vec![],
        vec![],
    )?;
    if let Some(lease_id) = agent.active_lease {
        app.emit(
            db,
            Some(due.group_id),
            EventPayload::ToolActivity {
                lease_id,
                tool: "inbox".into(),
                detail: format!("timeout: {detail}"),
            },
        )?;
    }
    Ok(())
}

async fn should_flush_idle(app: &App, agent_id: AgentId) -> bool {
    let db = app.db.lock().await;
    let Ok(Some(agent)) = db.get_agent(agent_id) else {
        app.inbox.clear(agent_id);
        return false;
    };
    if agent.active_lease.is_none() || agent.is_retired() {
        app.inbox.clear(agent_id);
        return false;
    }
    idle(agent.turn_state)
}

async fn remind_one(app: &App, due: Overdue) {
    let mut db = app.db.lock().await;
    let Ok(Some(agent)) = db.get_agent(due.agent_id) else {
        app.inbox.clear(due.agent_id);
        return;
    };
    if agent.active_lease.is_none() || agent.is_retired() {
        app.inbox.clear(due.agent_id);
        return;
    }
    if idle(agent.turn_state) {
        drop(db);
        flush(app, due.agent_id).await;
        return;
    }
    let threshold = app.config.inbox_timeout;
    if let Some(fresh) = app
        .inbox
        .claim_overdue(due.agent_id, due.oldest_seq, threshold)
    {
        let _ = emit_reminder(app, &mut db, &agent, &fresh);
    }
}

async fn tick(app: &App) {
    if app.upgrade.draining().await {
        return;
    }
    let mut attempted = std::collections::HashSet::new();
    for agent_id in app.inbox.queued_agents() {
        if should_flush_idle(app, agent_id).await {
            attempted.insert(agent_id);
            flush(app, agent_id).await;
        }
    }
    for due in app.inbox.overdue_candidates(app.config.inbox_timeout) {
        if !attempted.contains(&due.agent_id) {
            remind_one(app, due).await;
        }
    }
}

pub async fn watch(app: App, mut stop: watch::Receiver<bool>) {
    let inbox_step =
        (app.config.inbox_timeout / 4).clamp(Duration::from_millis(50), Duration::from_secs(5));
    let hint_step = hint::tick_interval();
    let inspect_step = inspect::tick_interval();
    let interact_step = interact::tick_interval();
    let retention_delay = retention::startup_delay();
    let retention_step = retention::tick_interval();
    let lifecycle_step = Duration::from_secs(60);
    let now = tokio::time::Instant::now();
    let mut inbox_timer = tokio::time::interval_at(now + inbox_step, inbox_step);
    let mut hint_timer = tokio::time::interval_at(now + hint_step, hint_step);
    let mut inspect_timer = tokio::time::interval_at(now + inspect_step, inspect_step);
    let mut interact_timer = tokio::time::interval_at(now + interact_step, interact_step);
    let mut retention_timer = tokio::time::interval_at(now + retention_delay, retention_step);
    let mut lifecycle_timer = tokio::time::interval_at(now + lifecycle_step, lifecycle_step);
    interact_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    inbox_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    hint_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    inspect_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    retention_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = stop.changed() => return,
            _ = inbox_timer.tick() => tick(&app).await,
            _ = hint_timer.tick() => hint::tick(&app).await,
            _ = inspect_timer.tick() => inspect::tick(&app).await,
            _ = interact_timer.tick() => interact::tick(&app).await,
            _ = retention_timer.tick() => retention::tick(&app).await,
            _ = lifecycle_timer.tick() => prune::tick(&app).await,
        }
    }
}

#[cfg(test)]
mod tests;
