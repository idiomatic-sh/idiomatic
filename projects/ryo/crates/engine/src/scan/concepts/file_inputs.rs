//! Per-file `FileInputsReader` (`PlanInputs` + `ScreenFileServicePort`) and `FileResourcesReader` (`Resources` + `RenderRows`).

mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
