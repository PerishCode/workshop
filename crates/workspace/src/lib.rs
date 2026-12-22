use workshop_core::Status;

pub fn health() -> Status {
    Status::Ready
}

pub mod cleanup;
mod error;
mod files;
mod finish;
mod git;
mod push;
mod source;
mod ticket;
mod worktree;

pub use cleanup::{PlanRequest, ScanOptions, apply, plan, retire, scan};
pub use error::{Result, WorkspaceError};
pub use finish::{FinishOutcome, FinishRequest, FinishResult, finish};
pub use push::{PushReport, push};
pub use source::{Doctor, Upstream, doctor, doctor_live, fetch, resolve_origin_head};
pub use ticket::Ticket;
pub use worktree::{
    Checkout, OpenRequest, branch_hash, check, group_worktrees_root, open,
    standalone_worktrees_root, unmerged_commits, workshop_home,
};
