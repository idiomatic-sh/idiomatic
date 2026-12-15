//! Plain-data snapshot and validated restore for [`crate::Programs`].

mod constants;
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
