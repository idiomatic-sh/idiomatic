//! Per-file witness evaluator, tagged pattern cache, lazy fact index, and `WitnessRunService`.

pub(crate) mod constants;
pub(crate) mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
