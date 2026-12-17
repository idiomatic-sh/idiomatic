//! Whole-file reader delivery (`WorkerFile`), static opener traits, and `TypedReader::visit` driver.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(in crate::scan) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
