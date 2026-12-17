//! Static engine-side fact access contract and uninhabited no-lend provider.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
