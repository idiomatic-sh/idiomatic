//! Per-file `FileInputsReader` (`PlanInputs` + `ScreenFileServicePort`) and `FileResourcesReader` (`Resources` + `RenderRows`).

mod constants;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
