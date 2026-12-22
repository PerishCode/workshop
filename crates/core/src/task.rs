use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Implement,
    Verify,
    Repair,
    Decide,
    Investigate,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Open,
    Submitted,
    Verified,
    Rejected,
    Repairing,
    Settled,
    Cancelled,
}

impl TaskStatus {
    pub fn is_open_work(self) -> bool {
        matches!(
            self,
            Self::Open | Self::Submitted | Self::Rejected | Self::Repairing
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskPhase {
    #[default]
    Queued,
    Working,
    Verifying,
    Blocked,
    Review,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Copy, Default)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    #[default]
    Pending,
    Doing,
    Done,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TaskStep {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub status: StepStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub group_id: GroupId,
    pub kind: TaskKind,
    pub assignee_agent_id: AgentId,
    pub issuer_agent_id: Option<AgentId>,
    pub status: TaskStatus,
    pub repair_budget: u32,
    pub repair_count: u32,
    pub title: String,
    pub summary: Option<String>,
    pub material_ids: Vec<MaterialId>,
    pub verdict: Option<String>,
    #[serde(default)]
    pub item_id: Option<ItemId>,
    #[serde(default)]
    pub parent_task_id: Option<TaskId>,
    #[serde(default)]
    pub phase: TaskPhase,
    #[serde(default)]
    pub progress: Option<u8>,
    #[serde(default)]
    pub status_note: Option<String>,
    #[serde(default)]
    pub steps: Vec<TaskStep>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub started_at: Option<time::OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub submitted_at: Option<time::OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub settled_at: Option<time::OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: time::OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: time::OffsetDateTime,
}

impl Task {
    pub fn recompute_progress(&mut self) -> Option<u8> {
        if !self.steps.is_empty() {
            let done = self
                .steps
                .iter()
                .filter(|s| s.status == StepStatus::Done)
                .count();
            let pct = ((done * 100) / self.steps.len()).min(100) as u8;
            self.progress = Some(pct);
            return self.progress;
        }
        self.progress = self.progress.map(|p| p.min(100));
        self.progress
    }

    pub fn effective_progress(&self) -> Option<u8> {
        if let Some(p) = self.progress {
            return Some(p.min(100));
        }
        if self.steps.is_empty() {
            return None;
        }
        let done = self
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Done)
            .count();
        Some(((done * 100) / self.steps.len()).min(100) as u8)
    }

    pub fn touch_started(&mut self, at: time::OffsetDateTime) {
        let active = matches!(self.phase, TaskPhase::Working | TaskPhase::Verifying)
            || self
                .steps
                .iter()
                .any(|s| matches!(s.status, StepStatus::Doing | StepStatus::Done));
        if self.started_at.is_none() && active {
            self.started_at = Some(at);
        }
    }

    pub fn transition(
        &mut self,
        next: TaskStatus,
        lease: &Lease,
        generation: u64,
    ) -> Result<(), CoreError> {
        use TaskStatus::*;
        lease.check(generation)?;
        if lease.group_id != self.group_id
            || (matches!(next, Submitted | Repairing) && lease.agent_id != self.assignee_agent_id)
        {
            return Err(CoreError::Stale);
        }
        match (self.status, next) {
            (Open | Repairing, Submitted)
            | (Submitted, Verified | Rejected)
            | (Verified, Settled)
            | (Open | Submitted | Verified | Rejected | Repairing, Cancelled) => {}
            (Rejected, Repairing) if self.repair_count < self.repair_budget => {
                self.repair_count += 1
            }
            (Rejected, Repairing) => return Err(CoreError::Exhausted),
            _ => return Err(CoreError::Transition(self.status, next)),
        }
        let now = time::OffsetDateTime::now_utc();
        self.status = next;
        self.updated_at = now;
        match next {
            Submitted => {
                self.phase = TaskPhase::Review;
                self.started_at.get_or_insert(now);
                self.submitted_at.get_or_insert(now);
            }
            Verified | Settled => {
                self.phase = TaskPhase::Done;
                self.progress = Some(100);
                self.started_at.get_or_insert(now);
                self.settled_at.get_or_insert(now);
            }
            Rejected => {
                self.phase = TaskPhase::Blocked;
            }
            Repairing => {
                self.phase = TaskPhase::Working;
                self.started_at.get_or_insert(now);
            }
            Cancelled => {
                self.phase = TaskPhase::Done;
            }
            Open => {}
        }
        Ok(())
    }

    pub fn submit(&mut self, lease: &Lease, generation: u64) -> Result<(), CoreError> {
        self.transition(TaskStatus::Submitted, lease, generation)
    }

    pub fn verify(&mut self, lease: &Lease, generation: u64) -> Result<(), CoreError> {
        self.transition(TaskStatus::Verified, lease, generation)
    }

    pub fn reject(&mut self, lease: &Lease, generation: u64) -> Result<(), CoreError> {
        self.transition(TaskStatus::Rejected, lease, generation)
    }

    pub fn start_repair(&mut self, lease: &Lease, generation: u64) -> Result<(), CoreError> {
        self.transition(TaskStatus::Repairing, lease, generation)
    }

    pub fn settle(&mut self, lease: &Lease, generation: u64) -> Result<(), CoreError> {
        self.transition(TaskStatus::Settled, lease, generation)
    }

    pub fn cancel(&mut self, lease: &Lease, generation: u64) -> Result<(), CoreError> {
        self.transition(TaskStatus::Cancelled, lease, generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_work_statuses() {
        use TaskStatus::*;
        for s in [Open, Submitted, Rejected, Repairing] {
            assert!(s.is_open_work());
        }
        for s in [Verified, Settled, Cancelled] {
            assert!(!s.is_open_work());
        }
    }

    #[test]
    fn legacy_json_and_progress_calculation() {
        let tid = TaskId::new();
        let gid = GroupId::new();
        let aid = AgentId::new();
        let legacy = serde_json::json!({
            "id": tid,
            "group_id": gid,
            "kind": "implement",
            "assignee_agent_id": aid,
            "issuer_agent_id": null,
            "status": "open",
            "repair_budget": 1,
            "repair_count": 0,
            "title": "Legacy task",
            "summary": "Details",
            "material_ids": [],
            "verdict": null,
            "created_at": "2026-12-19T00:00:00Z",
            "updated_at": "2026-12-19T00:00:00Z"
        });
        let mut task: Task = serde_json::from_value(legacy).unwrap();
        assert_eq!(task.phase, TaskPhase::Queued);
        assert_eq!(task.progress, None);
        assert!(task.steps.is_empty());
        assert!(task.item_id.is_none());
        assert!(task.parent_task_id.is_none());
        assert!(task.started_at.is_none());
        assert!(task.submitted_at.is_none());
        assert!(task.settled_at.is_none());

        task.progress = Some(140);
        assert_eq!(task.recompute_progress(), Some(100));

        task.progress = None;
        task.steps = vec![
            TaskStep {
                id: "s1".into(),
                label: "Model".into(),
                status: StepStatus::Done,
            },
            TaskStep {
                id: "s2".into(),
                label: "Route".into(),
                status: StepStatus::Doing,
            },
            TaskStep {
                id: "s3".into(),
                label: "Test".into(),
                status: StepStatus::Pending,
            },
        ];
        assert_eq!(task.effective_progress(), Some(33));
        assert_eq!(task.recompute_progress(), Some(33));
        task.steps[1].status = StepStatus::Done;
        task.steps[2].status = StepStatus::Done;
        assert_eq!(task.recompute_progress(), Some(100));
    }
}
