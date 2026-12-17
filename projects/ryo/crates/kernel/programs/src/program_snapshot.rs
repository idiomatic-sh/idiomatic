//! Plain-data snapshot and validated restore for [`crate::load::types::Programs`].

mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
