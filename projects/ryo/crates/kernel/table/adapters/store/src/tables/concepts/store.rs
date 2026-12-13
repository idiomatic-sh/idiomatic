//! Worker-local packing operations and dependencies.

pub(crate) mod interface;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
