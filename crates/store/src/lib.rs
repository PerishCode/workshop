use workshop_core::Status;

pub fn health() -> Status {
    Status::Ready
}

mod board;
pub mod channel;
mod dashboard;
mod db;
mod event;
mod group;
pub mod schema;
pub mod store;
pub use db::InstanceLock;
pub use event::EventRetentionReport;
pub use store::*;
mod project;
