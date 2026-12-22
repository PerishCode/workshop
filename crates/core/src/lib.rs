#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ready,
    Pending,
}

pub fn health(states: &[Status]) -> &'static str {
    if states.contains(&Status::Pending) {
        "pending"
    } else {
        "ready"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending() {
        assert_eq!(health(&[Status::Ready, Status::Pending]), "pending");
    }
}

pub mod channel;
pub mod id;
pub use channel::*;
pub use id::*;
pub mod runtime;
pub use runtime::*;
pub mod group;
pub use group::*;
pub mod board;
pub use board::*;
pub mod task;
pub use task::*;
pub mod project;
pub use project::*;
pub mod dashboard;
pub use dashboard::*;
pub mod event;
pub use event::*;
pub mod error {
    #[derive(Debug, thiserror::Error, PartialEq, Eq)]
    pub enum CoreError {
        #[error("invalid transition from {0:?} to {1:?}")]
        Transition(crate::TaskStatus, crate::TaskStatus),
        #[error("repair budget exhausted")]
        Exhausted,
        #[error("inactive or stale agent lease")]
        Stale,
        #[error("lease overflow")]
        Overflow,
        #[error("reserved system tag cannot be edited: {0}")]
        ReservedTag(String),
    }
}
pub use error::*;

pub use runtime::daemon::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub has_older: bool,
    pub has_newer: bool,
    pub oldest_cursor: Option<i64>,
    pub newest_cursor: Option<i64>,
}
