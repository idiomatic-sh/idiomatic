//! Per-file witness evaluator, tagged pattern cache, lazy fact index, and `WitnessRunService`.

pub(crate) mod constants;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
