//! Surviving-candidate condition, window, extent, and suppression evaluation concept.

pub(crate) mod constants;
pub mod factory;
pub mod interface;
mod schema;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
