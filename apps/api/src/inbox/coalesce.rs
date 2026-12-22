use super::*;

pub(super) const DEFAULT_MS: u64 = 7_000;
const CAP_FACTOR: u32 = 2;
const MAX_MS: u64 = 15_000;

pub(super) fn window() -> Duration {
    let ms = std::env::var("WORKSHOP_WAKE_DEBOUNCE_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_MS);
    Duration::from_millis(ms.min(MAX_MS))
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
    fn default_window_is_seven_seconds() {
        assert!((5_000..=10_000).contains(&DEFAULT_MS));
        assert_eq!(DEFAULT_MS, 7_000);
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
