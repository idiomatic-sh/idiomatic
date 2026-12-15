//! Statement sessions borrowing one recorder across all checking phases.

pub(crate) mod factory;
/// Statement session provider and borrowed statement checks.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
