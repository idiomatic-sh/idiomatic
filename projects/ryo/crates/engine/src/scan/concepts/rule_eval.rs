//! Per-rule operator evaluation, restricted-frame execution, and row placement helpers.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
