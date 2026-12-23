use super::*;

fn build_sha() -> Option<String> {
    option_env!("WORKSHOP_BUILD_SHA")
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("WORKSHOP_GIT_SHA")
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        })
}

pub async fn save(app: &App, notify: Option<(GroupId, AgentId)>, from_boot_id: uuid::Uuid) {
    let Some((group_id, agent_id)) = notify else {
        return;
    };
    let notice = UpgradeNotice {
        group_id,
        agent_id,
        from_boot_id: Some(from_boot_id),
        target_sha: build_sha(),
        requested_at: Clock::now_utc(),
    };
    let _ = app.db.lock().await.save_upgrade_notice(&notice);
}

pub async fn clear(app: &App) {
    let _ = app.db.lock().await.clear_upgrade_notice();
}

pub async fn notify_completed(app: &App) {
    let prepared = {
        let mut db = app.db.lock().await;
        let Ok(Some(notice)) = db.take_upgrade_notice() else {
            return;
        };
        let Ok(Some(group)) = db.get_group(notice.group_id) else {
            return;
        };
        if group.is_retired() {
            return;
        }
        let target = db
            .get_agent(notice.agent_id)
            .ok()
            .flatten()
            .filter(|a| !a.is_retired());
        let Some(agent) = target else {
            return;
        };
        let sha = build_sha()
            .or(notice.target_sha)
            .unwrap_or_else(|| "unknown".into());
        let body = format!(
            "Daemon upgrade completed (boot_id={}, sha={sha})",
            app.upgrade.boot
        );
        let woke = if agent.active_lease.is_some() {
            vec![agent.id]
        } else {
            Vec::new()
        };
        let mentions = vec![agent.name.clone()];
        let Ok(post) = routes::board::system_post(
            app,
            &mut db,
            group.id,
            "upgrade_completed",
            body,
            mentions,
            woke.clone(),
            Vec::new(),
        ) else {
            return;
        };
        (!woke.is_empty()).then_some((group.id, agent.id, post))
    };
    let Some((group_id, agent_id, post)) = prepared else {
        return;
    };
    app.inbox.enqueue(
        agent_id,
        inbox::Item {
            group_id,
            seq: post.seq,
            author: post.author_label,
            body: post.body,
            queued_at: std::time::Instant::now(),
            task: None,
        },
        Vec::new(),
    );
    inbox::flush(app, agent_id).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::log::tests::{seed_started_turn, test_app};

    #[tokio::test]
    async fn upgrade_notice_posts_wakes_and_clears_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let app = test_app(dir.path());
        let (agent_id, _) = seed_started_turn(&app);
        let group_id = app
            .db
            .lock()
            .await
            .get_agent(agent_id)
            .unwrap()
            .unwrap()
            .group_id;
        let from_boot = uuid::Uuid::new_v4();
        save(&app, Some((group_id, agent_id)), from_boot).await;
        assert!(app.db.lock().await.take_upgrade_notice().unwrap().is_some());
        save(&app, Some((group_id, agent_id)), from_boot).await;
        notify_completed(&app).await;
        notify_completed(&app).await;
        let mut db = app.db.lock().await;
        let posts = db.list_posts(group_id, 0).unwrap();
        let notices: Vec<_> = posts
            .iter()
            .filter(|p| p.system_event.as_deref() == Some("upgrade_completed"))
            .collect();
        assert_eq!(notices.len(), 1);
        assert!(
            notices[0]
                .body
                .contains(&format!("boot_id={}", app.upgrade.boot))
        );
        assert!(notices[0].body.contains("sha="));
        assert_eq!(notices[0].woke_agent_ids, vec![agent_id]);
        assert!(db.take_upgrade_notice().unwrap().is_none());
    }
}
