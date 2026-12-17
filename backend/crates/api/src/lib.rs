pub mod auth;
pub mod erp;
pub mod error;
pub mod integration;
pub mod legacy;
pub mod openapi;
pub mod routes;

pub use routes::{AppState, build_router};
