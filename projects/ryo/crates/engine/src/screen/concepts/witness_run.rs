//! Per-file witness evaluator, tagged pattern cache, lazy fact index, and `WitnessRunService`.

pub(crate) mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
