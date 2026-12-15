//! Lower a multi-register `ChainState` into a canonical `TreePattern` with rarest-kind anchor plans.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
