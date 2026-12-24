use crate::*;

const EVENT: &str = "group_stalled";
const DEFAULT_COOLDOWN_MINS: i64 = 30;

fn cooldown_mins() -> i64 {
    std::env::var("WORKSHOP_STALL_COOLDOWN_MINS")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|m| *m >= 0)
        .unwrap_or(DEFAULT_COOLDOWN_MINS)
}

fn fp_tag(fingerprint: &str) -> String {
    format!("[fp:{fingerprint}]")
}

fn group_tag(group_id: GroupId) -> String {
    format!("({group_id})")
}

fn should_alert(posts: &[Post], item: &StalledGroup, now: Clock, cooldown: time::Duration) -> bool {
    let fp = fp_tag(&item.fingerprint);
    let gid = group_tag(item.group_id);
    let reason = format!("reason={}", item.reason);
    for post in posts.iter().rev() {
        if post.system_event.as_deref() != Some(EVENT) {
            continue;
        }
        if post.body.contains(&fp) {
            return false;
        }
        if post.body.contains(&gid)
            && post.body.contains(&reason)
            && now - post.created_at < cooldown
        {
            return false;
        }
    }
    true
}

fn alert_body(item: &StalledGroup) -> String {
    let fp = fp_tag(&item.fingerprint);
    if item.reason == "unescalated_blocker" {
        let seq = item.last_leader_seq.unwrap_or(0);
        let excerpt = item.excerpt.as_deref().unwrap_or("");
        return format!(
            "[Group Stalled] \"{}\" ({}) · reason={} · idle={}m · seq=#{} {fp}\nLeader excerpt: {excerpt}\nNo pending interaction found. Triage whether to escalate or assist without auto-waking the group.",
            item.group_title, item.group_id, item.reason, item.idle_mins, seq
        );
    }
    format!(
        "[Group Stalled] \"{}\" ({}) · reason={} · idle={}m {fp}\nNo active turn, open work, or pending interaction. Verify whether this ephemeral group is waiting externally or stuck.",
        item.group_title, item.group_id, item.reason, item.idle_mins
    )
}

pub async fn tick(app: &App) -> usize {
    if app.upgrade.draining().await {
        return 0;
    }
    let now = Clock::now_utc();
    let threshold_mins = Store::stall_threshold_mins();
    let cooldown = time::Duration::minutes(cooldown_mins());
    let mut db = app.db.lock().await;
    let Some(sec_id) = db.get_secretary_config().ok().and_then(|c| c.group_id) else {
        return 0;
    };
    let Some(sec_group) = db.get_group(sec_id).ok().flatten() else {
        return 0;
    };
    if sec_group.status != GroupStatus::Active || sec_group.retired_at.is_some() {
        return 0;
    }
    let Ok(stalled) = db.detect_stalled_groups(now, threshold_mins) else {
        return 0;
    };
    if stalled.is_empty() {
        return 0;
    }
    let mut posts = db.list_posts(sec_id, 0).unwrap_or_default();
    let mut posted = 0usize;
    for item in stalled {
        if !should_alert(&posts, &item, now, cooldown) {
            continue;
        }
        let body = alert_body(&item);
        if let Ok(post) = routes::board::system_post(
            app,
            &mut db,
            sec_id,
            EVENT,
            body,
            Vec::new(),
            Vec::new(),
            Vec::new(),
        ) {
            posts.push(post);
            posted += 1;
        }
    }
    posted
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddrV4;
    use std::time::Duration;
    use tokio::sync::broadcast;

    fn test_app(dir: &std::path::Path) -> App {
        let mut cfg = config::Config {
            runtime: None,
            dir: dir.to_path_buf(),
            bind: "127.0.0.1:0".parse::<SocketAddrV4>().unwrap(),
            host: "localhost".into(),
            web: None,
            inbox_timeout: Duration::from_secs(300),
        };
        let bridge = bridge::Runtime::new(&mut cfg);
        let upgrade = upgrade::Upgrade::new(&cfg);
        Arc::new(Context {
            config: cfg,
            db: Mutex::new(Store::open(dir.join("state")).unwrap()),
            prompts: Default::default(),
            operations: Default::default(),
            inbox: Default::default(),
            bus: broadcast::channel(64).0,
            bridge,
            browser: Default::default(),
            gui: Default::default(),
            upgrade,
            quota: Default::default(),
            read_limit: Default::default(),
        })
    }

    fn seed_group(db: &Store, title: &str, labels: Vec<&str>, at: Clock) -> Group {
        let g = Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: title.into(),
            goal: None,
            scope: None,
            bylaws_rev: 0,
            labels: labels.into_iter().map(str::to_string).collect(),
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
            created_at: at,
            updated_at: at,
        };
        db.create_group(&g).unwrap();
        g
    }

    fn seed_leader(db: &Store, gid: GroupId, at: Clock) -> Agent {
        let a = Agent {
            id: AgentId::new(),
            group_id: gid,
            template_id: None,
            provider_id: None,
            name: "Leader".into(),
            tags: vec![SYSTEM_LEADER.into()],
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "gpt-5".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            base_branch: None,
            worktree_path: None,
            branch: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            created_at: at,
            retired_at: None,
            retire_reason: None,
        };
        db.create_agent(&a).unwrap();
        let mut g = db.get_group(gid).unwrap().unwrap();
        g.leader_agent_id = Some(a.id);
        db.update_group(&g).unwrap();
        a
    }

    #[tokio::test]
    async fn probe_posts_once_dedups_and_never_wakes_business_group() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let now = Clock::now_utc();
        let old = now - time::Duration::minutes(75);
        let (sec_id, biz_id, biz_leader_id) = {
            let db = app.db.lock().await;
            let sec = seed_group(&db, "Secretary", vec!["resident"], now);
            let _ = seed_leader(&db, sec.id, now);
            db.save_secretary_config(&SecretaryConfig {
                group_id: Some(sec.id),
                ..Default::default()
            })
            .unwrap();
            let biz = seed_group(&db, "EphemeralBiz", vec![], old);
            let leader = seed_leader(&db, biz.id, old);
            (sec.id, biz.id, leader.id)
        };

        assert_eq!(tick(&app).await, 1);
        assert_eq!(tick(&app).await, 0);
        assert!(!app.inbox.has_items(biz_leader_id));

        let posts = app.db.lock().await.list_posts(sec_id, 0).unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].system_event.as_deref(), Some(EVENT));
        assert!(posts[0].woke_agent_ids.is_empty());
        assert!(posts[0].body.contains(&biz_id.to_string()));
        assert!(posts[0].body.contains("EphemeralBiz"));
        assert!(posts[0].body.contains("silent_stall"));

        {
            let mut db = app.db.lock().await;
            db.append_post(Post {
                id: PostId::new(),
                seq: 0,
                group_id: biz_id,
                author_agent_id: Some(biz_leader_id),
                author_label: "Leader".into(),
                origin: PostOrigin::Agent,
                system_event: None,
                body: "BLOCKED waiting on external check".into(),
                mentions: Vec::new(),
                woke_agent_ids: Vec::new(),
                material_ids: Vec::new(),
                created_at: now,
            })
            .unwrap();
        }
        assert_eq!(tick(&app).await, 1);
        assert_eq!(tick(&app).await, 0);
        assert!(!app.inbox.has_items(biz_leader_id));

        let posts = app.db.lock().await.list_posts(sec_id, 0).unwrap();
        assert_eq!(posts.len(), 2);
        assert!(posts[1].woke_agent_ids.is_empty());
        assert!(posts[1].body.contains("unescalated_blocker"));
        assert!(posts[1].body.contains("BLOCKED waiting on external check"));

        {
            let mut db = app.db.lock().await;
            db.append_post(Post {
                id: PostId::new(),
                seq: 0,
                group_id: biz_id,
                author_agent_id: Some(biz_leader_id),
                author_label: "Leader".into(),
                origin: PostOrigin::Agent,
                system_event: None,
                body: "阻塞：等待外部评审结果".into(),
                mentions: Vec::new(),
                woke_agent_ids: Vec::new(),
                material_ids: Vec::new(),
                created_at: now,
            })
            .unwrap();
        }
        assert_eq!(tick(&app).await, 0);
        assert_eq!(app.db.lock().await.list_posts(sec_id, 0).unwrap().len(), 2);
    }
}
