use crate::store::*;
use rusqlite::params;
use time::OffsetDateTime;
use workshop_core::*;

#[derive(Debug, Clone, serde::Serialize)]
pub struct HumanNote {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub surface: String,
    pub agent_id: Option<AgentId>,
    pub agent_name: Option<String>,
    pub excerpt: String,
}

fn excerpt(text: &str) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    clean.chars().take(240).collect()
}

fn turn_note(turn: &Turn, agent_name: Option<String>) -> HumanNote {
    HumanNote {
        at: turn.started_at,
        surface: "agentchat".into(),
        agent_id: Some(turn.agent_id),
        agent_name,
        excerpt: excerpt(&turn.prompt),
    }
}

fn steer_note(turn: &Turn, steer: &TurnSteer, agent_name: Option<String>) -> HumanNote {
    HumanNote {
        at: steer.sent_at,
        surface: "agentchat".into(),
        agent_id: Some(turn.agent_id),
        agent_name,
        excerpt: excerpt(&steer.text),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct NonLeafStepBudget {
    pub window: &'static str,
    pub total_turns: u64,
    pub over_5_turns: u64,
    pub over_10_turns: u64,
    pub over_5_rate: f64,
    pub over_10_rate: f64,
    pub max_tool_count: u64,
}

impl Store {
    pub fn non_leaf_step_budget(&self) -> Result<NonLeafStepBudget> {
        let cutoff = OffsetDateTime::now_utc() - time::Duration::hours(24);
        let mut agents = Vec::new();
        for group in self.list_groups()? {
            agents.extend(self.list_agents(group.id)?);
        }
        let turns = self.list_turns(None)?;
        let mut counts = Vec::new();
        for turn in turns.into_iter().filter(|turn| turn.started_at >= cutoff) {
            let Some(agent) = agents.iter().find(|agent| agent.id == turn.agent_id) else {
                continue;
            };
            if agent.is_leader() || agent.tags.iter().any(|tag| tag == "secretary:deputy") {
                counts.push(turn.effective_tool_count());
            }
        }
        let total = counts.len() as u64;
        let over_5 = counts.iter().filter(|count| **count > 5).count() as u64;
        let over_10 = counts.iter().filter(|count| **count > 10).count() as u64;
        Ok(NonLeafStepBudget {
            window: "24h",
            total_turns: total,
            over_5_turns: over_5,
            over_10_turns: over_10,
            over_5_rate: rate(over_5, total),
            over_10_rate: rate(over_10, total),
            max_tool_count: counts.into_iter().max().unwrap_or(0),
        })
    }
}

fn rate(value: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        value as f64 / total as f64
    }
}

fn ensure_dispatch_column(
    tx: &rusqlite::Connection,
    column: &str,
    definition: &str,
) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare("PRAGMA table_info(dispatches)")?;
    let exists = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(std::result::Result::ok)
        .any(|name| name == column);
    if !exists {
        tx.execute_batch(&format!(
            "ALTER TABLE dispatches ADD COLUMN {column} {definition};"
        ))?;
    }
    Ok(())
}

pub(crate) fn migrate(tx: &rusqlite::Connection) -> rusqlite::Result<()> {
    ensure_dispatch_column(tx, "preauthorized_reply", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_dispatch_column(tx, "reply_agent_id", "TEXT")?;
    Ok(())
}

impl Store {
    pub fn get_secretary_config(&self) -> Result<SecretaryConfig> {
        Ok(one(
            &self.0,
            "SELECT data FROM settings WHERE key='secretary_config'",
            [],
        )?
        .unwrap_or_default())
    }

    pub fn save_secretary_config(&self, config: &SecretaryConfig) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('secretary_config',?)",
            [json(config)?],
        )?)
    }

    pub fn create_dispatch(&self, item: &Dispatch) -> Result<()> {
        changed(self.0.execute(
            "INSERT INTO dispatches(data, preauthorized_reply, reply_agent_id) VALUES (?, ?, ?)",
            params![
                json(item)?,
                item.preauthorized_reply as i64,
                item.reply_agent_id.map(|id| id.to_string()),
            ],
        )?)
    }

    pub fn get_dispatch(&self, id: DispatchId) -> Result<Option<Dispatch>> {
        one(
            &self.0,
            "SELECT data FROM dispatches WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn update_dispatch(&self, item: &Dispatch) -> Result<()> {
        changed(self.0.execute(
            "UPDATE dispatches SET data=?, preauthorized_reply=?, reply_agent_id=? WHERE id=?",
            params![
                json(item)?,
                item.preauthorized_reply as i64,
                item.reply_agent_id.map(|id| id.to_string()),
                item.id.to_string(),
            ],
        )?)
    }

    pub fn list_dispatches(
        &self,
        status: Option<DispatchStatus>,
        target_group_id: Option<GroupId>,
        limit: usize,
    ) -> Result<Vec<Dispatch>> {
        let cap = limit.clamp(1, 200) as i64;
        let mut sql = String::from("SELECT data FROM dispatches WHERE 1=1");
        if status.is_some() {
            sql.push_str(" AND status=?");
        }
        if target_group_id.is_some() {
            sql.push_str(" AND target_group_id=?");
        }
        sql.push_str(" ORDER BY rowid DESC LIMIT ?");
        let mut values: Vec<String> = Vec::new();
        if let Some(value) = status {
            values.push(serde_json::to_value(value)?.as_str().unwrap().to_string());
        }
        if let Some(value) = target_group_id {
            values.push(value.to_string());
        }
        values.push(cap.to_string());
        many(&self.0, &sql, rusqlite::params_from_iter(values))
    }

    pub fn list_dispatches_for_ingress(&self, ingress_id: IngressId) -> Result<Vec<Dispatch>> {
        many(
            &self.0,
            "SELECT data FROM dispatches WHERE json_extract(data,'$.source_ingress_id')=? ORDER BY rowid DESC",
            [ingress_id.to_string()],
        )
    }

    pub fn create_wake_alarm(&self, item: &WakeAlarm) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO wake_alarms(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn get_wake_alarm(&self, id: WakeId) -> Result<Option<WakeAlarm>> {
        one(
            &self.0,
            "SELECT data FROM wake_alarms WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn update_wake_alarm(&self, item: &WakeAlarm) -> Result<()> {
        changed(self.0.execute(
            "UPDATE wake_alarms SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }

    pub fn list_wake_alarms(
        &self,
        group_id: Option<GroupId>,
        status: Option<WakeStatus>,
        limit: usize,
    ) -> Result<Vec<WakeAlarm>> {
        let cap = limit.clamp(1, 200) as i64;
        let mut sql = String::from("SELECT data FROM wake_alarms WHERE 1=1");
        if group_id.is_some() {
            sql.push_str(" AND group_id=?");
        }
        if status.is_some() {
            sql.push_str(" AND status=?");
        }
        sql.push_str(" ORDER BY json_extract(data,'$.wake_at') ASC LIMIT ?");
        let mut values: Vec<String> = Vec::new();
        if let Some(value) = group_id {
            values.push(value.to_string());
        }
        if let Some(value) = status {
            values.push(serde_json::to_value(value)?.as_str().unwrap().to_string());
        }
        values.push(cap.to_string());
        many(&self.0, &sql, rusqlite::params_from_iter(values))
    }

    pub fn group_last_human_at(&self, group_id: GroupId) -> Result<Option<OffsetDateTime>> {
        Ok(self.group_latest_human_note(group_id)?.map(|note| note.at))
    }

    pub fn group_latest_human_note(&self, group_id: GroupId) -> Result<Option<HumanNote>> {
        let mut notes = self
            .list_posts(group_id, 0)?
            .into_iter()
            .filter(|post| post.origin == PostOrigin::Human)
            .map(|post| HumanNote {
                at: post.created_at,
                surface: "board".into(),
                agent_id: None,
                agent_name: None,
                excerpt: excerpt(&post.body),
            })
            .collect::<Vec<_>>();
        for turn in self.list_turns(Some(group_id))? {
            let agent_name = self.get_agent(turn.agent_id)?.map(|agent| agent.name);
            if turn.origin == TurnOrigin::Human {
                notes.push(turn_note(&turn, agent_name.clone()));
            }
            for steer in turn
                .steers
                .iter()
                .filter(|steer| steer.origin == TurnOrigin::Human)
            {
                notes.push(steer_note(&turn, steer, agent_name.clone()));
            }
        }
        Ok(notes.into_iter().max_by_key(|note| note.at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Duration;

    #[test]
    fn latest_human_note_covers_posts_turns_and_steers() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join("workshop.db")).unwrap();
        let now = OffsetDateTime::now_utc();
        let group = Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: "Ops".into(),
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
        store.create_group(&group).unwrap();
        let agent = Agent {
            id: AgentId::new(),
            group_id: group.id,
            name: "Worker".into(),
            tags: vec![SYSTEM_WORKER.into()],
            template_id: None,
            provider_id: None,
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "gpt-5.4".into(),
            effort: Effort::Medium,
            context: None,
            cwd: None,
            repo_root: None,
            branch: None,
            base_branch: None,
            worktree_path: None,
            active_lease: None,
            turn_state: TurnState::Completed,
            retired_at: None,
            retire_reason: None,
            created_at: now,
        };
        store.create_agent(&agent).unwrap();
        let post_at = now - Duration::minutes(10);
        store
            .append_post(Post {
                id: PostId::new(),
                group_id: group.id,
                seq: 0,
                author_agent_id: None,
                author_label: "hanyuanxi".into(),
                origin: PostOrigin::Human,
                system_event: None,
                body: "Board approval first".into(),
                mentions: vec![],
                woke_agent_ids: vec![],
                material_ids: vec![],
                created_at: post_at,
            })
            .unwrap();
        let first = store.group_latest_human_note(group.id).unwrap().unwrap();
        assert_eq!(first.surface, "board");
        assert_eq!(first.excerpt, "Board approval first");
        assert_eq!(store.group_last_human_at(group.id).unwrap(), Some(post_at));

        let turn_at = now - Duration::minutes(5);
        let steer_at = now - Duration::minutes(1);
        let lease = store
            .issue_lease(Lease {
                id: LeaseId::new(),
                agent_id: agent.id,
                group_id: group.id,
                generation: 0,
                harness: HarnessKind::Codex,
                model: "gpt-5.4".into(),
                token_hash: "hash".into(),
                thread_ref: None,
                charter_rev: 1,
                bylaws_rev: 0,
                active: true,
                started_at: turn_at,
                ended_at: None,
            })
            .unwrap();
        let turn = Turn {
            id: TurnId::new(),
            group_id: group.id,
            agent_id: agent.id,
            lease_id: lease.id,
            template_id: None,
            harness: HarnessKind::Codex,
            model: "gpt-5.4".into(),
            state: TurnState::Completed,
            origin: TurnOrigin::Human,
            source_label: None,
            source_ref: None,
            trigger_task_id: None,
            prompt: "Direct chat prompt".into(),
            steers: vec![TurnSteer {
                id: TurnId::new().to_string(),
                origin: TurnOrigin::Human,
                source_label: None,
                source_ref: None,
                text: "Steer override approved".into(),
                sent_at: steer_at,
                output_offset: Some(0),
                tool_index: 0,
            }],
            output: String::new(),
            tools: Vec::new(),
            tool_outputs: Vec::new(),
            tool_count: 0,
            stdout_bytes: 0,
            usage: TokenUsage::default(),
            started_at: turn_at,
            ended_at: Some(steer_at),
            ops_summary: None,
            error: None,
        };
        store.create_turn(&turn).unwrap();
        let latest = store.group_latest_human_note(group.id).unwrap().unwrap();
        assert_eq!(latest.surface, "agentchat");
        assert_eq!(latest.agent_id, Some(agent.id));
        assert_eq!(latest.agent_name.as_deref(), Some("Worker"));
        assert_eq!(latest.excerpt, "Steer override approved");
        assert_eq!(latest.at, steer_at);
        assert_eq!(store.group_last_human_at(group.id).unwrap(), Some(steer_at));
        let encoded = serde_json::to_value(&latest).unwrap();
        assert!(encoded["at"].is_string());
    }

    #[test]
    fn dispatch_preauth_migration_and_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workshop.db");
        let store = Store::open(&path).unwrap();
        migrate(&store.0).unwrap();
        let now = OffsetDateTime::now_utc();
        let group = Group {
            id: GroupId::new(),
            parent_group_id: None,
            title: "Target".into(),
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
        store.create_group(&group).unwrap();
        let reply_id = AgentId::new();
        let item = Dispatch {
            id: DispatchId::new(),
            target_group_id: group.id,
            summary: "Check".into(),
            body: "Run".into(),
            source_ingress_id: Some(IngressId::new()),
            material_ids: Vec::new(),
            trigger: DispatchTrigger::Immediate,
            deliver_after: None,
            auto_deliver: true,
            wake_target: true,
            status: DispatchStatus::Queued,
            note: None,
            delivered_post_id: None,
            created_at: now,
            updated_at: now,
            issuer_group_id: None,
            issuer_agent_id: None,
            delivered_at: None,
            completed_at: None,
            preauthorized_reply: true,
            reply_agent_id: Some(reply_id),
        };
        store.create_dispatch(&item).unwrap();
        let loaded = store.get_dispatch(item.id).unwrap().unwrap();
        assert!(loaded.preauthorized_reply);
        assert_eq!(loaded.reply_agent_id, Some(reply_id));
        let (flag, col): (i64, Option<String>) = store
            .0
            .query_row(
                "SELECT preauthorized_reply, reply_agent_id FROM dispatches WHERE id=?",
                [item.id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(flag, 1);
        assert_eq!(col.as_deref(), Some(reply_id.to_string().as_str()));
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert!(reopened.get_dispatch(item.id).unwrap().is_some());
    }
}
