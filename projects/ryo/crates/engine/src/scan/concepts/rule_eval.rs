//! Per-rule operator evaluation, restricted-frame execution, and row placement helpers.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
