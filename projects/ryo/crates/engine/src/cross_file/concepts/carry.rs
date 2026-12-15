//! Worker-to-coordinator handover transfer, packing, suffix finalization, and file-order join.

pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
