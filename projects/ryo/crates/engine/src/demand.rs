//! Whole-relation column demand resolution for shared per-file catalog tables.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
