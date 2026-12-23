use super::*;

pub(super) mod fanin;
mod policy;

pub(super) const DEFAULT_MS: u64 = 20_000;
const CAP_FACTOR: u32 = 2;
const MAX_MS: u64 = 30_000;

#[derive(Clone, Copy)]
pub(super) struct Config {
    pub coalesce: Duration,
    pub fanin: Duration,
    pub fanin_cap: Duration,
}

impl Config {
    pub(super) fn from_env() -> Self {
        let coalesce = window();
        let (fanin, fanin_cap) = fanin::window(coalesce.is_zero());
        Self {
            coalesce,
            fanin,
            fanin_cap,
        }
    }

    #[cfg(test)]
    pub(super) fn window_only(coalesce: Duration) -> Self {
        Self {
            coalesce,
            fanin: coalesce,
            fanin_cap: coalesce.saturating_mul(CAP_FACTOR),
        }
    }
}

pub(super) fn window() -> Duration {
    let raw = std::env::var("WORKSHOP_WAKE_COALESCE_MS")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var("WORKSHOP_WAKE_DEBOUNCE_MS").ok());
    let ms = raw
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_MS);
    Duration::from_millis(ms.min(MAX_MS))
}

pub(super) fn config() -> Config {
    Config::from_env()
}

pub(super) fn merge_duplicate(
    items: &mut [Entry],
    item: &Item,
    materials: &[(MaterialId, String)],
) -> bool {
    if item.seq > 0
        && items
            .iter()
            .any(|e| e.item.group_id == item.group_id && e.item.seq == item.seq)
    {
        return true;
    }
    let Some(ref task) = item.task else {
        return false;
    };
    let Some(existing) = items.iter_mut().find(|e| {
        e.item.group_id == item.group_id
            && e.item
                .task
                .as_ref()
                .is_some_and(|t| t.id == task.id && t.action == task.action)
    }) else {
        return false;
    };
    if let Some(detail) = task.detail.as_ref().filter(|d| !d.trim().is_empty())
        && let Some(prev) = existing.item.task.as_mut()
    {
        prev.detail = Some(detail.clone());
    }
    for mat in materials {
        if !existing.materials.iter().any(|m| m.0 == mat.0) {
            existing.materials.push(mat.clone());
        }
    }
    true
}

pub(super) fn non_leaf(agent: &Agent) -> bool {
    agent.is_leader() || policy::secretary_tag(&agent.tags)
}

pub(super) fn delay(
    first_at: Instant,
    last_at: Instant,
    now: Instant,
    window: Duration,
) -> Option<Duration> {
    fanin::delay(first_at, last_at, now, window, policy::cap(window))
}

fn is_immediate(post: &Post) -> bool {
    post.origin == PostOrigin::Human
        || post
            .system_event
            .as_deref()
            .is_some_and(fanin::is_exempt_event)
        || fanin::is_exempt_text(&post.body)
}

pub(super) fn has_immediate_post(db: &Store, items: &[fanin::EntryMeta]) -> bool {
    let mut mins: HashMap<GroupId, i64> = HashMap::new();
    for item in items {
        if item.seq > 0 {
            mins.entry(item.group_id)
                .and_modify(|m| *m = (*m).min(item.seq))
                .or_insert(item.seq);
        }
    }
    for (gid, min_seq) in mins {
        let Ok(posts) = db.list_posts(gid, min_seq - 1) else {
            continue;
        };
        let matched = posts.iter().any(|post| {
            items
                .iter()
                .any(|item| item.group_id == gid && item.seq == post.seq)
                && is_immediate(post)
        });
        if matched {
            return true;
        }
    }
    false
}

pub(super) fn all_acked(
    group_id: GroupId,
    cursor: Option<&Cursor>,
    items: &[fanin::EntryMeta],
) -> bool {
    let Some(cursor) = cursor else {
        return false;
    };
    !items.is_empty()
        && items
            .iter()
            .all(|item| item.group_id == group_id && item.seq > 0 && item.seq <= cursor.last_seq)
}

pub(super) fn wait(
    app: &App,
    db: &Store,
    agent: &Agent,
    cursor: Option<&Cursor>,
    cfg: Config,
) -> Option<Duration> {
    if !non_leaf(agent) {
        policy::decision(agent, 0, "leaf", 0);
        return None;
    }
    let Some(snap) = app.inbox.snapshot(agent.id) else {
        policy::decision(agent, 0, "empty", 0);
        return None;
    };
    if all_acked(agent.group_id, cursor, &snap.items) {
        policy::decision(agent, 0, "acked", snap.items.len());
        return None;
    }
    if has_immediate_post(db, &snap.items) {
        policy::decision(agent, 0, "urgent_or_human", snap.items.len());
        return None;
    }
    if fanin::has_exempt_entry(db, &snap.items) {
        policy::decision(agent, 0, "blocked_or_rejected", snap.items.len());
        return None;
    }
    let now = Instant::now();
    if agent.is_leader() && fanin::has_wave_entry(agent, &snap.items) {
        if !fanin::has_active_leaf_tasks(db, agent.group_id, agent.id) {
            policy::decision(agent, 0, "wave_without_active_leaf", snap.items.len());
            return None;
        }
        let wait = fanin::delay(snap.first_at, snap.last_at, now, cfg.fanin, cfg.fanin_cap);
        policy::decision(
            agent,
            wait.map_or(0, |value| value.as_millis() as u64),
            "wave_fanin",
            snap.items.len(),
        );
        return wait;
    }
    let wait = delay(snap.first_at, snap.last_at, now, cfg.coalesce);
    policy::decision(
        agent,
        wait.map_or(0, |value| value.as_millis() as u64),
        "coalesced",
        snap.items.len(),
    );
    wait
}

pub(super) fn schedule(app: &App, agent_id: AgentId, wait: Duration, cfg: Config) {
    let Some(token) = app.inbox.arm_timer(agent_id) else {
        return;
    };
    let owned = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(wait).await;
        if owned.inbox.take_timer(agent_id, token) {
            super::flush_config(&owned, agent_id, cfg).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(origin: PostOrigin, event: Option<&str>, body: &str) -> Post {
        Post {
            id: PostId::new(),
            seq: 1,
            group_id: GroupId::new(),
            author_agent_id: None,
            author_label: "test".into(),
            origin,
            system_event: event.map(str::to_string),
            body: body.into(),
            mentions: Vec::new(),
            woke_agent_ids: Vec::new(),
            material_ids: Vec::new(),
            created_at: Clock::now_utc(),
        }
    }

    #[test]
    fn default_window_is_twenty_seconds() {
        assert_eq!(DEFAULT_MS, 20_000);
        assert!(DEFAULT_MS <= MAX_MS);
        assert_eq!(
            policy::cap(Duration::from_millis(DEFAULT_MS)),
            Duration::from_secs(30)
        );
        assert_eq!(
            policy::cap(Duration::from_millis(200)),
            Duration::from_millis(400)
        );
    }

    #[test]
    fn secretary_tags_are_non_leaf() {
        assert!(policy::secretary_tag(&["secretary:envoy".into()]));
        assert!(policy::secretary_tag(&["secretary:deputy".into()]));
        assert!(!policy::secretary_tag(&["secretary".into()]));
    }

    #[test]
    fn merge_duplicate_dedups_same_task_action_and_merges_materials() {
        let gid = GroupId::new();
        let tid = TaskId::new();
        let m1 = MaterialId::new();
        let m2 = MaterialId::new();
        let make = |seq: i64, action: &str, detail: &str| Item {
            group_id: gid,
            seq,
            author: "Worker".into(),
            body: format!("seq {seq}"),
            queued_at: Instant::now(),
            task: Some(TaskNotice {
                id: tid,
                kind: "implement".into(),
                action: action.into(),
                actor: "Worker".into(),
                title: "Task".into(),
                detail: Some(detail.into()),
            }),
        };
        let mut items = vec![Entry {
            item: make(1, "submitted", "first"),
            materials: vec![(m1, "a".into())],
        }];
        let dup = make(2, "submitted", "second");
        assert!(merge_duplicate(
            &mut items,
            &dup,
            &[(m1, "a".into()), (m2, "b".into())]
        ));
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].item.task.as_ref().unwrap().detail.as_deref(),
            Some("second")
        );
        assert_eq!(items[0].materials.len(), 2);
        let other = make(3, "rejected", "fix");
        assert!(!merge_duplicate(&mut items, &other, &[]));
    }

    #[test]
    fn immediate_posts_bypass_debounce() {
        for post in [
            post(PostOrigin::Human, None, "hello"),
            post(PostOrigin::System, Some("task_blocked"), "blocked"),
            post(PostOrigin::System, Some("task_failed"), "failed"),
            post(PostOrigin::Agent, None, "[P0] stop"),
            post(PostOrigin::Agent, None, "[URGENT] act"),
            post(PostOrigin::Agent, None, "priority=\"critical\""),
            post(PostOrigin::Agent, None, "priority=\"high\""),
            post(PostOrigin::Agent, None, "priority=\"urgent\""),
        ] {
            assert!(is_immediate(&post));
        }
    }

    #[test]
    fn ordinary_posts_do_not_bypass_debounce() {
        assert!(!is_immediate(&post(
            PostOrigin::Agent,
            None,
            "routine update"
        )));
        assert!(!is_immediate(&post(
            PostOrigin::System,
            Some("interaction_pending"),
            "queued"
        )));
    }

    fn seed_task(db: &Store, gid: GroupId, aid: AgentId) -> Task {
        let now = Clock::now_utc();
        let task = Task {
            id: TaskId::new(),
            group_id: gid,
            kind: TaskKind::Implement,
            assignee_agent_id: aid,
            issuer_agent_id: None,
            status: TaskStatus::Open,
            repair_budget: 1,
            repair_count: 0,
            title: "Wave".into(),
            summary: Some("run".into()),
            material_ids: Vec::new(),
            verdict: None,
            item_id: None,
            parent_task_id: None,
            phase: TaskPhase::Working,
            progress: None,
            status_note: None,
            steps: Vec::new(),
            started_at: Some(now),
            submitted_at: None,
            settled_at: None,
            created_at: now,
            updated_at: now,
        };
        db.create_task(&task).unwrap();
        task
    }

    fn seed_seat(db: &mut Store, gid: GroupId, name: &str, tags: Vec<&str>) -> Agent {
        let now = Clock::now_utc();
        let agent = Agent {
            id: AgentId::new(),
            group_id: gid,
            template_id: None,
            provider_id: None,
            name: name.into(),
            tags: tags.into_iter().map(String::from).collect(),
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "test".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: now,
            retired_at: None,
            retire_reason: None,
        };
        let lease = Lease {
            id: LeaseId::new(),
            agent_id: agent.id,
            group_id: gid,
            generation: 1,
            harness: HarnessKind::Codex,
            model: "test".into(),
            token_hash: "h".into(),
            thread_ref: None,
            charter_rev: 1,
            bylaws_rev: 0,
            active: true,
            started_at: now,
            ended_at: None,
        };
        db.create_agent(&agent).unwrap();
        db.issue_lease(lease).unwrap();
        db.get_agent(agent.id).unwrap().unwrap()
    }

    fn wave_item(gid: GroupId, seq: i64, tid: TaskId, detail: Option<&str>) -> Item {
        Item {
            group_id: gid,
            seq,
            author: "System".into(),
            body: format!("Submitted {tid}"),
            queued_at: Instant::now(),
            task: Some(TaskNotice {
                id: tid,
                kind: "implement".into(),
                action: "submitted".into(),
                actor: "System".into(),
                title: "Wave".into(),
                detail: detail.map(str::to_string),
            }),
        }
    }

    #[tokio::test]
    async fn wave_fanin_holds_until_last_leaf_then_flushes_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::bridge::log::tests::test_app(dir.path());
        let now = Clock::now_utc();
        let group = Group {
            id: GroupId::new(),
            title: "Wave".into(),
            parent_group_id: None,
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: Vec::new(),
            leader_agent_id: None,
            status: GroupStatus::Active,
            sort_order: None,
            retired_at: None,
            retire_reason: None,
            hint_muted: false,
            hint_until_human: false,
            hint_snoozed_until: None,
            hint_interval_mins: None,
            hint_consecutive: 0,
            last_hint_at: None,
            created_at: now,
            updated_at: now,
        };
        let (leader, w2_lease, t1, t2) = {
            let mut db = app.db.lock().await;
            db.create_group(&group).unwrap();
            let leader = seed_seat(&mut db, group.id, "Leader", vec![SYSTEM_LEADER]);
            let w1 = seed_seat(&mut db, group.id, "W1", vec![SYSTEM_WORKER]);
            let w2 = seed_seat(&mut db, group.id, "W2", vec![SYSTEM_WORKER]);
            let l1 = w1.active_lease.unwrap();
            let l2 = w2.active_lease.unwrap();
            let t1 = seed_task(&db, group.id, w1.id);
            let t2 = seed_task(&db, group.id, w2.id);
            let t1 = db
                .transition_task(t1.id, TaskStatus::Submitted, l1, 1)
                .unwrap();
            (leader, l2, t1, t2)
        };
        let cfg = Config {
            coalesce: Duration::from_millis(20),
            fanin: Duration::from_secs(5),
            fanin_cap: Duration::from_secs(10),
        };
        app.inbox.enqueue(
            leader.id,
            wave_item(group.id, 1, t1.id, Some("done 1")),
            vec![],
        );
        flush_config(&app, leader.id, cfg).await;
        assert!(app.inbox.has_items(leader.id));
        app.db
            .lock()
            .await
            .transition_task(t2.id, TaskStatus::Submitted, w2_lease, 1)
            .unwrap();
        app.inbox.enqueue(
            leader.id,
            wave_item(group.id, 2, t2.id, Some("done 2")),
            vec![],
        );
        flush_config(&app, leader.id, cfg).await;
        assert!(!app.inbox.has_items(leader.id));
    }
}
