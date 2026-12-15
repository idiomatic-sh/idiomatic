//! Row deduplication (`WorkerTablesServicePort::distinct`) and sorted unique-key iteration (`DistinctKeys`).

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;

pub(crate) use service::empty_distinct_keys;
