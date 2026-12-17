//! Whole-relation column demand resolution for shared per-file catalog tables.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
