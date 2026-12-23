use super::{
    bound_turn_state, prune,
    reaper::{
        Action, classify_agent, clean_runtime_dir, cleanup_stale_disk_at, tick_at,
        worktree_is_clean,
    },
};
use crate::{bridge::log::tests::test_app, *};
use std::{fs, path::PathBuf, process::Command};

fn make_group(db: &Store) -> GroupId {
    let now = Clock::now_utc();
    let gid = GroupId::new();
    db.create_group(&Group {
        id: gid,
        title: "ReaperGroup".into(),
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
    })
    .unwrap();
    gid
}

fn make_agent(
    gid: GroupId,
    name: &str,
    tags: Vec<&str>,
    state: TurnState,
    created_at: Clock,
    wt: Option<PathBuf>,
) -> Agent {
    Agent {
        id: AgentId::new(),
        group_id: gid,
        template_id: None,
        provider_id: None,
        name: name.into(),
        tags: tags.into_iter().map(str::to_string).collect(),
        harness: HarnessKind::Codex,
        tier: Tier::Light,
        model: "gpt-6.2-sol".into(),
        effort: Effort::Medium,
        context: None,
        cwd: None,
        repo_root: None,
        base_branch: None,
        worktree_path: wt,
        branch: None,
        active_lease: None,
        turn_state: state,
        created_at,
        retired_at: None,
        retire_reason: None,
    }
}

fn seed_leased_agent(db: &mut Store, agent: &Agent) -> Lease {
    db.create_agent(agent).unwrap();
    db.issue_lease(Lease {
        id: LeaseId::new(),
        agent_id: agent.id,
        group_id: agent.group_id,
        generation: 1,
        harness: agent.harness,
        model: agent.model.clone(),
        token_hash: "tok".into(),
        thread_ref: None,
        charter_rev: 0,
        bylaws_rev: 0,
        active: true,
        started_at: agent.created_at,
        ended_at: None,
    })
    .unwrap()
}

fn make_task(gid: GroupId, aid: AgentId, status: TaskStatus, at: Clock) -> Task {
    Task {
        id: TaskId::new(),
        group_id: gid,
        kind: TaskKind::Implement,
        assignee_agent_id: aid,
        issuer_agent_id: None,
        status,
        repair_budget: 1,
        repair_count: 0,
        title: "t".into(),
        summary: None,
        material_ids: Vec::new(),
        verdict: None,
        item_id: None,
        parent_task_id: None,
        phase: TaskPhase::Queued,
        progress: None,
        status_note: None,
        steps: Vec::new(),
        started_at: None,
        submitted_at: None,
        settled_at: None,
        created_at: at,
        updated_at: at,
    }
}

fn seed_task(db: &mut Store, lease: &Lease, target: TaskStatus, at: Clock) -> TaskId {
    let task = make_task(lease.group_id, lease.agent_id, TaskStatus::Open, at);
    let tid = task.id;
    db.create_task(&task).unwrap();
    let seq: &[TaskStatus] = match target {
        TaskStatus::Open => &[],
        TaskStatus::Submitted => &[TaskStatus::Submitted],
        TaskStatus::Verified => &[TaskStatus::Submitted, TaskStatus::Verified],
        TaskStatus::Settled => &[
            TaskStatus::Submitted,
            TaskStatus::Verified,
            TaskStatus::Settled,
        ],
        TaskStatus::Rejected => &[TaskStatus::Submitted, TaskStatus::Rejected],
        TaskStatus::Cancelled => &[TaskStatus::Cancelled],
        TaskStatus::Repairing => &[
            TaskStatus::Submitted,
            TaskStatus::Rejected,
            TaskStatus::Repairing,
        ],
    };
    let mut updated = task;
    for next in seq {
        updated = db
            .transition_task(tid, *next, lease.id, lease.generation)
            .unwrap();
    }
    let expected = updated.updated_at;
    updated.updated_at = at;
    db.progress_task(&updated, expected).unwrap();
    tid
}

fn ago_min(m: i64) -> Clock {
    Clock::now_utc() - time::Duration::minutes(m)
}

fn ago_days(d: i64) -> Clock {
    Clock::now_utc() - time::Duration::days(d)
}

fn leaf(gid: GroupId, name: &str, tags: &[&str], created_at: Clock) -> Agent {
    make_agent(
        gid,
        name,
        tags.to_vec(),
        TurnState::Completed,
        created_at,
        None,
    )
}

fn seed_mat(
    db: &mut Store,
    gid: GroupId,
    aid: AgentId,
    name: &str,
    content: &str,
    at: Clock,
) -> MaterialId {
    db.create_material(Material {
        id: MaterialId::new(),
        group_id: gid,
        name: name.into(),
        version: 1,
        kind: MaterialKind::Report,
        content: content.into(),
        author_agent_id: Some(aid),
        created_at: at,
    })
    .unwrap()
    .id
}

#[test]
fn bound_turn_state_matches_inbox() {
    assert_eq!(bound_turn_state(false), TurnState::Completed);
    assert_eq!(bound_turn_state(true), TurnState::Queued);
}

#[test]
fn exemptions_and_busy_guards() {
    let gid = GroupId::new();
    let now = Clock::now_utc();
    let old = now - time::Duration::minutes(30);
    let inbox = inbox::Inbox::default();
    for tags in [
        vec![SYSTEM_LEADER],
        vec![SYSTEM_WORKER, "resident"],
        vec![SYSTEM_WORKER, "persistent"],
        vec![SYSTEM_WORKER, "standing"],
        vec![SYSTEM_WORKER, "secretary:deputy"],
        vec![SYSTEM_WORKER, "secretary:envoy"],
    ] {
        let a = leaf(gid, "Exempt", &tags, old);
        assert!(!prune::is_ephemeral_leaf(&a));
        assert_eq!(classify_agent(&a, &inbox, &[], None, now), None);
    }
    for busy in [TurnState::Started, TurnState::Streaming, TurnState::Queued] {
        let a = make_agent(gid, "Busy", vec![SYSTEM_WORKER], busy, old, None);
        assert_eq!(classify_agent(&a, &inbox, &[], None, now), None);
    }
    let queued = leaf(gid, "Inbox", &[SYSTEM_WORKER], old);
    inbox.enqueue(
        queued.id,
        inbox::Item {
            group_id: gid,
            seq: 1,
            author: "Leader".into(),
            body: "hi".into(),
            queued_at: std::time::Instant::now(),
            task: None,
        },
        Vec::new(),
    );
    assert_eq!(classify_agent(&queued, &inbox, &[], None, now), None);
}

#[test]
fn classifies_rules_a_b_c() {
    let gid = GroupId::new();
    let now = Clock::now_utc();
    let inbox = inbox::Inbox::default();
    let a = leaf(gid, "A", &[SYSTEM_WORKER], now - time::Duration::minutes(6));
    assert_eq!(
        classify_agent(&a, &inbox, &[], None, now),
        Some(Action::Orphan)
    );
    let young = leaf(
        gid,
        "Young",
        &[SYSTEM_WORKER],
        now - time::Duration::minutes(4),
    );
    assert_eq!(classify_agent(&young, &inbox, &[], None, now), None);
    let rejected = vec![make_task(gid, a.id, TaskStatus::Rejected, now)];
    assert_eq!(
        classify_agent(&a, &inbox, &rejected, None, now),
        Some(Action::Settled)
    );
    let v_old = vec![make_task(
        gid,
        a.id,
        TaskStatus::Verified,
        now - time::Duration::minutes(6),
    )];
    assert_eq!(
        classify_agent(&a, &inbox, &v_old, None, now),
        Some(Action::Verified)
    );
    assert_eq!(
        classify_agent(
            &a,
            &inbox,
            &v_old,
            Some(now - time::Duration::minutes(2)),
            now
        ),
        None
    );
    let s_old = vec![make_task(
        gid,
        a.id,
        TaskStatus::Submitted,
        now - time::Duration::minutes(21),
    )];
    assert_eq!(
        classify_agent(&a, &inbox, &s_old, None, now),
        Some(Action::Submitted)
    );
    let s_new = vec![make_task(
        gid,
        a.id,
        TaskStatus::Submitted,
        now - time::Duration::minutes(10),
    )];
    assert_eq!(classify_agent(&a, &inbox, &s_new, None, now), None);
}

#[tokio::test]
async fn tick_at_enforces_rules_dirty_worktree_and_exemptions() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let now = Clock::now_utc();
    let dirty_repo = dir.path().join("dirty");
    fs::create_dir_all(&dirty_repo).unwrap();
    let init = Command::new("git")
        .args(["init"])
        .current_dir(&dirty_repo)
        .output()
        .unwrap();
    assert!(init.status.success());
    fs::write(dirty_repo.join("uncommitted.txt"), "keep").unwrap();
    assert!(!worktree_is_clean(&dirty_repo));

    let ids = {
        let mut db = app.db.lock().await;
        let gid = make_group(&db);
        let orphan = leaf(gid, "Orphan", &[SYSTEM_WORKER], ago_min(6));
        let settled = leaf(gid, "Settled", &[SYSTEM_WORKER], ago_min(2));
        let verified = leaf(gid, "Verified", &[SYSTEM_WORKER], ago_min(10));
        let submitted = leaf(gid, "Submitted", &[SYSTEM_WORKER], ago_min(25));
        let dirty = make_agent(
            gid,
            "Dirty",
            vec![SYSTEM_WORKER],
            TurnState::Completed,
            ago_min(20),
            Some(dirty_repo.clone()),
        );
        let resident = leaf(gid, "Resident", &[SYSTEM_WORKER, "resident"], ago_min(60));
        seed_leased_agent(&mut db, &orphan);
        let l_settled = seed_leased_agent(&mut db, &settled);
        let l_verified = seed_leased_agent(&mut db, &verified);
        let l_submitted = seed_leased_agent(&mut db, &submitted);
        let l_dirty = seed_leased_agent(&mut db, &dirty);
        seed_leased_agent(&mut db, &resident);
        seed_task(&mut db, &l_settled, TaskStatus::Settled, now);
        let v_tid = seed_task(&mut db, &l_verified, TaskStatus::Verified, ago_min(6));
        let s_tid = seed_task(&mut db, &l_submitted, TaskStatus::Submitted, ago_min(21));
        seed_task(&mut db, &l_dirty, TaskStatus::Settled, now);
        let mat_id = seed_mat(
            &mut db,
            gid,
            submitted.id,
            "delivery",
            "keep me",
            ago_min(21),
        );
        (
            orphan.id,
            settled.id,
            verified.id,
            v_tid,
            submitted.id,
            s_tid,
            mat_id,
            dirty.id,
            resident.id,
        )
    };
    let (orphan_id, settled_id, verified_id, v_tid, submitted_id, s_tid, mat_id, dirty_id, res_id) =
        ids;

    assert_eq!(tick_at(&app, now).await, 4);
    let db = app.db.lock().await;
    assert!(db.get_agent(orphan_id).unwrap().unwrap().is_retired());
    assert!(db.get_agent(settled_id).unwrap().unwrap().is_retired());
    assert!(db.get_agent(verified_id).unwrap().unwrap().is_retired());
    assert_eq!(
        db.get_task(v_tid).unwrap().unwrap().status,
        TaskStatus::Settled
    );
    let s_agent = db.get_agent(submitted_id).unwrap().unwrap();
    assert!(s_agent.is_retired() && s_agent.active_lease.is_none());
    assert_eq!(
        db.get_task(s_tid).unwrap().unwrap().status,
        TaskStatus::Submitted
    );
    assert!(db.get_material(mat_id).unwrap().is_some());
    assert!(!db.get_agent(dirty_id).unwrap().unwrap().is_retired());
    assert!(dirty_repo.join("uncommitted.txt").exists());
    assert!(!db.get_agent(res_id).unwrap().unwrap().is_retired());
}

#[tokio::test]
async fn cleanup_stale_disk_preserves_recent_and_all_db_rows() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_app(dir.path());
    let now = Clock::now_utc();
    let (old_id, fresh_id, old_res_id, mat_id) = {
        let mut db = app.db.lock().await;
        let gid = make_group(&db);
        let mut old = leaf(gid, "OldLeaf", &[SYSTEM_WORKER], ago_days(10));
        old.retired_at = Some(ago_days(8));
        let mut fresh = leaf(gid, "FreshLeaf", &[SYSTEM_WORKER], ago_days(5));
        fresh.retired_at = Some(ago_days(5));
        let mut old_res = leaf(gid, "OldRes", &[SYSTEM_WORKER, "resident"], ago_days(10));
        old_res.retired_at = Some(ago_days(9));
        for a in [&old, &fresh, &old_res] {
            db.create_agent(a).unwrap();
        }
        let mat_id = seed_mat(&mut db, gid, old.id, "audit", "permanent", ago_days(8));
        (old.id, fresh.id, old_res.id, mat_id)
    };
    let old_dir = dir.path().join("runtime/codex").join(old_id.to_string());
    let fresh_dir = dir.path().join("runtime/pi").join(fresh_id.to_string());
    let res_dir = dir.path().join("runtime/agy").join(old_res_id.to_string());
    fs::create_dir_all(old_dir.join("empty")).unwrap();
    fs::write(old_dir.join("big.log"), vec![b'a'; 1024 * 1024 + 1]).unwrap();
    fs::write(old_dir.join("big.jsonl"), vec![b'b'; 1024 * 1024 + 1]).unwrap();
    fs::write(old_dir.join("temp.tmp"), b"t").unwrap();
    fs::create_dir_all(&fresh_dir).unwrap();
    fs::write(fresh_dir.join("big.log"), vec![b'c'; 1024 * 1024 + 1]).unwrap();
    fs::create_dir_all(&res_dir).unwrap();
    fs::write(res_dir.join("big.log"), vec![b'd'; 1024 * 1024 + 1]).unwrap();

    assert_eq!(cleanup_stale_disk_at(&app, now).await, 5);
    assert!(!old_dir.exists());
    assert!(fresh_dir.join("big.log").exists());
    assert!(res_dir.join("big.log").exists());
    let db = app.db.lock().await;
    assert!(db.get_agent(old_id).unwrap().is_some());
    assert!(db.get_material(mat_id).unwrap().is_some());

    let rt = dir.path().join("keep");
    fs::create_dir_all(&rt).unwrap();
    fs::write(rt.join("small.log"), b"ok").unwrap();
    assert_eq!(clean_runtime_dir(&rt), 0);
    assert!(rt.join("small.log").exists());
}
