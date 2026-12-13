//! Shared worker-local table handle (`WorkerTable`) and its internal storage variants.

pub mod interface;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
