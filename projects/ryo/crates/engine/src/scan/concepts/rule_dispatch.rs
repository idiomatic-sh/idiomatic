//! Per-rule fast-path screening, certified publication, cut-rule carry, and local dispatch.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
