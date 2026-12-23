use crate::{auth::Mode, *};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
pub mod assets;
pub mod diagnostics;
pub mod feedback;
pub mod health;
pub mod open;
pub mod org;
pub mod page;
pub mod preferences;
pub mod snapshot;
