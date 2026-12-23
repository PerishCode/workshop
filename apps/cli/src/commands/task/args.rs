use super::*;

#[derive(Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taskkind {
    Implement,
    Verify,
    Repair,
    Decide,
    Investigate,
}

#[derive(Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taskphase {
    Queued,
    Working,
    Verifying,
    Blocked,
    Review,
    Done,
}

#[derive(Clone, Copy, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taskstatus {
    Open,
    Submitted,
    Verified,
    Rejected,
    Repairing,
    Settled,
    Cancelled,
}

impl Taskstatus {
    pub(super) fn slug(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Submitted => "submitted",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::Repairing => "repairing",
            Self::Settled => "settled",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Args)]
pub struct Transition {
    #[arg(long, env = "WORKSHOP_GROUP_ID")]
    pub group: Uuid,
    #[arg(long, alias = "id")]
    pub task: Uuid,
    #[arg(long,aliases=["reason","note","body","description"])]
    pub verdict: Option<String>,
    #[arg(long, conflicts_with = "verdict")]
    pub verdict_file: Option<PathBuf>,
    #[arg(long, value_name = "ID|NAME")]
    pub from_material: Option<String>,

    #[arg(long = "material", num_args = 1..)]
    pub material_ids: Option<Vec<Uuid>>,
    #[arg(long)]
    pub keep_agent: bool,
}

#[derive(Args)]
pub struct Settleargs {
    #[command(flatten)]
    pub base: Transition,
    #[arg(long)]
    pub verify: bool,
}

#[derive(Args)]
pub struct Verifyargs {
    #[command(flatten)]
    pub base: Transition,
    #[arg(long)]
    pub settle: bool,
}

#[derive(Args)]
pub struct Submitargs {
    #[arg(long, env = "WORKSHOP_GROUP_ID")]
    pub group: Uuid,
    #[arg(long, alias = "id")]
    pub task: Uuid,
    #[arg(long, aliases = ["verdict","body","description","note"])]
    pub summary: Option<String>,
    #[arg(long, conflicts_with = "summary")]
    pub summary_file: Option<PathBuf>,
    #[arg(long, value_name = "ID|NAME")]
    pub from_material: Option<String>,
    #[arg(long = "material", num_args = 1..)]
    pub material_ids: Option<Vec<Uuid>>,
    #[arg(long)]
    pub wake: bool,
    #[arg(long, requires = "wake")]
    pub notify: Option<String>,
}

#[derive(Args)]
pub struct Rejectargs {
    #[command(flatten)]
    pub base: Transition,
    #[arg(long)]
    pub wake: bool,
}

#[derive(Subcommand)]
pub enum Task {
    List {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, conflicts_with = "assignee")]
        mine: bool,
        #[arg(long, value_enum)]
        status: Option<Taskstatus>,
        #[arg(long, value_name = "NAME|UUID")]
        assignee: Option<String>,
        #[arg(long, conflicts_with = "status")]
        open: bool,
        #[arg(long)]
        brief: bool,
        #[command(flatten)]
        page: group::PageArgs,
    },
    #[command(visible_alias = "get")]
    Show {
        #[arg(value_name = "TASK_ID", conflicts_with = "task")]
        target: Option<Uuid>,
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id", value_name = "TASK_ID")]
        task: Option<Uuid>,
    },
    Create {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, value_enum)]
        kind: Taskkind,
        #[arg(long, alias = "assignee-agent-id", value_name = "NAME|UUID")]
        assignee: String,
        #[arg(
            long,
            alias = "issuer-agent-id",
            env = "WORKSHOP_AGENT_ID",
            value_name = "NAME|UUID"
        )]
        issuer: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long, aliases=["body","description"], conflicts_with = "summary_file")]
        summary: Option<String>,
        #[arg(long, value_name = "PATH")]
        summary_file: Option<PathBuf>,
        #[arg(long, value_name = "ID|NAME")]
        from_material: Option<String>,
        #[arg(long)]
        repair_budget: Option<u32>,
        #[arg(long, alias = "item-id", value_name = "KEY|UUID")]
        item: Option<String>,
        #[arg(long, alias = "parent-task-id", value_name = "TASK_ID")]
        parent: Option<Uuid>,
        #[arg(long = "step", num_args = 1.., value_name = "LABEL")]
        steps: Vec<String>,
        #[arg(long = "material", num_args = 1..)]
        material_ids: Vec<Uuid>,
        #[arg(long)]
        wake: bool,
    },
    Progress {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id")]
        task: Uuid,
        #[arg(long, value_enum)]
        phase: Option<Taskphase>,
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
        progress: Option<u8>,
        #[arg(long, allow_hyphen_values = true)]
        note: Option<String>,
        #[arg(long = "step", num_args = 1.., value_name = "ID:STATUS")]
        steps: Vec<String>,
    },
    Submit(Submitargs),
    Verify(Verifyargs),
    Reject(Rejectargs),
    Repair(Transition),
    #[command(visible_alias = "finish")]
    Settle(Settleargs),
    Reopen(Transition),
    Cancel(Transition),
}
