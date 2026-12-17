//! Owner call preparation (`FrozenScan`), worker scratch lifecycle (`ScanScratch`), and file demand.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
