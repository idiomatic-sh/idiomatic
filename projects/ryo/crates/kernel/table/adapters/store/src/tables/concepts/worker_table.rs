//! Shared worker-local table handle (`WorkerTable`) and its internal storage variants.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
