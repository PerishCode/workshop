use workshop_core::Status;

pub fn health() -> Status {
    Status::Ready
}

pub mod ca;
pub mod codesign;
pub mod network;
pub mod trust;
pub use ca::*;
