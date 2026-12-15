//! Whole-file reader delivery (`WorkerFile`), static opener traits, and `TypedReader::visit` driver.

pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(in crate::scan) mod service_test;
mod types;
