//! Deterministic request validation contract, bounds, and measured service.

pub(crate) mod factory;
/// Request validation service contract.
pub mod interface;
/// Static depth and node budget constants for recursive host parameters.
pub mod schema;
mod service;

#[cfg(test)]
mod service_test;
