mod admission;
mod base;
mod broker;
pub(crate) mod callback;
mod draft;
pub(crate) mod im;
mod metrics;
mod office;

use crate::{auth::Mode, bridge::channel, *};
use axum::extract::{Json, Path, Query, State};
pub use base::router;
pub(crate) use base::{
    IngressQuery, Onboard, Resume, RouteInput, admin, check_user_write, enforce_read_limit,
    executive, isolated_envoy, member_reader, now, outbound, prepare_outbound,
    reject_unscoped_envoy, resolve_agent, resolve_footer_meta, secretary_reader, synced,
    wants_user_identity,
};
use serde::Deserialize;

include!("extra.rs");
