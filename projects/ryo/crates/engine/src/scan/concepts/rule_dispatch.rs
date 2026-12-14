//! Per-rule fast-path screening, certified publication, cut-rule carry, and local dispatch.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
