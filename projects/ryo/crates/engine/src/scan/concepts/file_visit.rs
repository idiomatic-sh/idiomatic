//! Owner call preparation (`FrozenScan`), worker scratch lifecycle (`ScanScratch`), and file demand.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
