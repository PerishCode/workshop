use super::*;

pub(super) const DEFAULT_MS: u64 = 15_000;
const CAP_FACTOR: u32 = 2;
const MAX_MS: u64 = 30_000;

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
    agent.is_leader() || agent.tags.iter().any(|tag| tag == "secretary:deputy")
}

pub(super) fn delay(
    first_at: Instant,
    last_at: Instant,
    now: Instant,
    window: Duration,
) -> Option<Duration> {
    if window.is_zero() {
        return None;
    }
    let quiet = last_at.checked_add(window)?;
    let cap = first_at.checked_add(window.saturating_mul(CAP_FACTOR))?;
    quiet
        .min(cap)
        .checked_duration_since(now)
        .filter(|d| !d.is_zero())
}

fn is_immediate(post: &Post) -> bool {
    let body = post.body.to_ascii_lowercase();
    post.origin == PostOrigin::Human
        || post
            .system_event
            .as_deref()
            .is_some_and(|event| event.starts_with("interaction_"))
        || body.contains("<workshop-system event=\"interaction_")
        || [
            "[urgent]",
            "[p0]",
            "priority=\"critical\"",
            "priority=critical",
        ]
        .iter()
        .any(|marker| body.contains(marker))
}

pub(super) fn has_immediate_post(db: &Store, items: &[(GroupId, i64)]) -> bool {
    let mut mins: HashMap<GroupId, i64> = HashMap::new();
    for &(gid, seq) in items {
        if seq > 0 {
            mins.entry(gid)
                .and_modify(|m| *m = (*m).min(seq))
                .or_insert(seq);
        }
    }
    for (gid, min_seq) in mins {
        let Ok(posts) = db.list_posts(gid, min_seq - 1) else {
            continue;
        };
        if posts.iter().any(|post| {
            items.iter().any(|(ig, seq)| *ig == gid && *seq == post.seq) && is_immediate(post)
        }) {
            return true;
        }
    }
    false
}

pub(super) fn all_acked(
    group_id: GroupId,
    cursor: Option<&Cursor>,
    items: &[(GroupId, i64)],
) -> bool {
    let Some(cursor) = cursor else {
        return false;
    };
    !items.is_empty()
        && items
            .iter()
            .all(|(gid, seq)| *gid == group_id && *seq > 0 && *seq <= cursor.last_seq)
}

pub(super) fn wait(
    app: &App,
    db: &Store,
    agent: &Agent,
    cursor: Option<&Cursor>,
    window: Duration,
) -> Option<Duration> {
    if !non_leaf(agent) || window.is_zero() {
        return None;
    }
    let snap = app.inbox.snapshot(agent.id)?;
    if all_acked(agent.group_id, cursor, &snap.refs) || has_immediate_post(db, &snap.refs) {
        return None;
    }
    delay(snap.first_at, snap.last_at, Instant::now(), window)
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
    fn default_window_is_fifteen_seconds() {
        assert_eq!(DEFAULT_MS, 15_000);
        assert!(DEFAULT_MS <= MAX_MS);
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
            post(PostOrigin::System, Some("interaction_created"), "created"),
            post(
                PostOrigin::System,
                None,
                "<workshop-system event=\"interaction_resolved\">",
            ),
            post(PostOrigin::Agent, None, "[P0] stop"),
            post(PostOrigin::Agent, None, "[URGENT] act"),
            post(PostOrigin::Agent, None, "priority=\"critical\""),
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
            Some("task_submitted"),
            "queued"
        )));
    }
}

pub(super) fn schedule(app: &App, agent_id: AgentId, wait: Duration, window: Duration) {
    let Some(token) = app.inbox.arm_timer(agent_id) else {
        return;
    };
    let owned = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(wait).await;
        if owned.inbox.take_timer(agent_id, token) {
            super::flush_window(&owned, agent_id, window).await;
        }
    });
}
