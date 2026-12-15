//! Whole-relation column demand resolution for shared per-file catalog tables.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
