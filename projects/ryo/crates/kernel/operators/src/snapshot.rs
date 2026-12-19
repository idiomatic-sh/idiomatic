//! Plain-data snapshot and validated restore for [`crate::prepare::types::PreparedProgram`].

pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
