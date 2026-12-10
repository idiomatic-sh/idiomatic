//! Static engine-side fact access contract and uninhabited no-lend provider.

pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
