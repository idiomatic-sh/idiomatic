//! Shared worker-local table handle (`WorkerTable`) and its internal storage variants.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
