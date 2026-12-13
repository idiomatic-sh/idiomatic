//! Column-buffered `Rows` writer backed by `TableFill` spares.

pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
