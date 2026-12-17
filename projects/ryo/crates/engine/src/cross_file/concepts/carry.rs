//! Worker-to-coordinator handover transfer, packing, suffix finalization, and file-order join.

pub mod factory;
pub mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
