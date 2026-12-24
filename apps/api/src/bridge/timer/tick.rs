use super::*;

enum Check {
    Skip,
    Proceed(HarnessKind),
}

fn expire_timer(db: &Store, mut timer: Timer, now: Clock) {
    timer.status = TimerStatus::Expired;
    timer.updated_at = now;
    let _ = db.update_timer(&timer);
}

fn check_due(db: &Store, id: TimerId, now: Clock) -> Check {
    let Ok(Some(mut timer)) = db.get_timer(id) else {
        return Check::Skip;
    };
    if !timer.status.is_active() || timer.next_fire_at > now {
        return Check::Skip;
    }
    let group = db.get_group(timer.group_id).ok().flatten();
    if group.is_none_or(|g| g.is_retired()) {
        expire_timer(db, timer, now);
        return Check::Skip;
    }
    let Some(agent) = db
        .get_agent(timer.target_agent_id)
        .ok()
        .flatten()
        .filter(|a| !a.is_retired())
    else {
        expire_timer(db, timer, now);
        return Check::Skip;
    };
    if let Some(window) = timer.active_hours
        && !window.contains(now)
    {
        timer.next_fire_at = window.next_open(now);
        timer.updated_at = now;
        let _ = db.update_timer(&timer);
        return Check::Skip;
    }
    Check::Proceed(agent.harness)
}

async fn defer_for_quota(app: &App, id: TimerId, now: Clock, remaining: f64, floor: f64) {
    let db = app.db.lock().await;
    let Ok(Some(mut timer)) = db.get_timer(id) else {
        return;
    };
    if !timer.status.is_active() {
        return;
    }
    timer.quota_deferred_count = timer.quota_deferred_count.saturating_add(1);
    timer.last_deferred_at = Some(now);
    timer.last_defer_reason = Some(format!(
        "quota_deferred: {remaining:.1}% below floor {floor:.1}%"
    ));
    timer.next_fire_at = next_after_defer(&timer, now);
    timer.updated_at = now;
    if db.update_timer(&timer).is_ok() {
        bridge::log::log_line(
            "timer",
            &format!(
                "quota_deferred timer_id={} group_id={} remaining_pct={remaining:.1} floor_pct={floor:.1} next_fire_at={}",
                timer.id, timer.group_id, timer.next_fire_at
            ),
        );
    }
}

async fn fire_one(app: &App, id: TimerId, now: Clock) -> bool {
    let (timer, saved, payload) = {
        let mut db = app.db.lock().await;
        let Ok(Some(mut timer)) = db.get_timer(id) else {
            return false;
        };
        if !timer.status.is_active() || timer.next_fire_at > now {
            return false;
        }
        let group_ok = db
            .get_group(timer.group_id)
            .ok()
            .flatten()
            .is_some_and(|g| !g.is_retired());
        let agent_ok = db
            .get_agent(timer.target_agent_id)
            .ok()
            .flatten()
            .is_some_and(|a| !a.is_retired());
        if !group_ok || !agent_ok {
            expire_timer(&db, timer, now);
            return false;
        }
        timer.run_count = timer.run_count.saturating_add(1);
        timer.last_fired_at = Some(now);
        timer.updated_at = now;
        if timer.run_count >= timer.max_runs {
            timer.status = TimerStatus::Completed;
        } else {
            timer.next_fire_at = next_after_fire(&timer, now);
        }
        if db.update_timer(&timer).is_err() {
            return false;
        }
        let payload = format_payload(&timer, timer.run_count);
        let post = Post {
            id: PostId::new(),
            seq: 0,
            group_id: timer.group_id,
            author_agent_id: None,
            author_label: "Timer".into(),
            origin: PostOrigin::System,
            system_event: Some("timer_fired".into()),
            body: payload.clone(),
            mentions: Vec::new(),
            woke_agent_ids: vec![timer.target_agent_id],
            material_ids: Vec::new(),
            created_at: now,
        };
        let Ok(saved) = db.append_post(post) else {
            return true;
        };
        let _ = app.emit(
            &db,
            Some(timer.group_id),
            EventPayload::PostCreated(saved.clone()),
        );
        (timer, saved, payload)
    };
    app.inbox.enqueue(
        timer.target_agent_id,
        inbox::Item {
            group_id: timer.group_id,
            seq: saved.seq,
            author: "Timer".into(),
            body: payload,
            queued_at: std::time::Instant::now(),
            task: None,
        },
        Vec::new(),
    );
    let owned = app.clone();
    let target = timer.target_agent_id;
    tokio::spawn(async move {
        inbox::flush(&owned, target).await;
    });
    bridge::log::log_line(
        "timer",
        &format!(
            "timer_fired timer_id={} group_id={} target_agent_id={} run={}/{}",
            timer.id, timer.group_id, timer.target_agent_id, timer.run_count, timer.max_runs
        ),
    );
    true
}

pub(crate) async fn tick_at(app: &App, now: Clock) -> usize {
    let due_ids: Vec<TimerId> = {
        let db = app.db.lock().await;
        db.list_due_timers(now, 100)
            .unwrap_or_default()
            .into_iter()
            .map(|t| t.id)
            .collect()
    };
    let floor = quota_floor_pct();
    let mut fired = 0usize;
    for id in due_ids {
        let harness = {
            let db = app.db.lock().await;
            match check_due(&db, id, now) {
                Check::Skip => continue,
                Check::Proceed(h) => h,
            }
        };
        if floor > 0.0 {
            let snapshot = app.quota.snapshot().await;
            if let Some(remaining) = quota_remaining_for_harness(&snapshot, harness)
                && remaining < floor
            {
                defer_for_quota(app, id, now, remaining, floor).await;
                continue;
            }
        }
        if fire_one(app, id, now).await {
            fired += 1;
        }
    }
    fired
}
