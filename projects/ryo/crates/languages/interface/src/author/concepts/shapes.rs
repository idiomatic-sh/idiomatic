//! Per-file expression-shape equivalence classes built bottom-up over `Elements`.

pub(crate) mod factory;
pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
