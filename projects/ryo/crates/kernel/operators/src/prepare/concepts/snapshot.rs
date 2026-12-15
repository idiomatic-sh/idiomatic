//! Plain-data snapshot and validated restore for [`crate::PreparedProgram`].

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
