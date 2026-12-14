//! Per-file symbol interning, derived names, and cross-file place resolution.

pub(crate) mod factory;
pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
