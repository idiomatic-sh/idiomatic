//! Surviving-candidate condition, window, extent, and suppression evaluation concept.

pub(crate) mod constants;
pub mod factory;
pub mod interface;
pub mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
