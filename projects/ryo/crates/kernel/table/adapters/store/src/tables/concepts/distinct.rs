//! Row deduplication (`WorkerTablesServicePort::distinct`) and sorted unique-key iteration (`DistinctKeys`).

pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
