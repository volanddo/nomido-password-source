//! Nomidocloud Home integration: per-user folder storage resolution and
//! internal provisioning/lifecycle endpoints.

pub mod routes;
#[allow(dead_code)] // Some helpers are reserved for the integration suite
pub mod storage;

pub use routes::routes;
