//! Cross-file `PlanInputs`, `Resources`, `RenderRows`, joined frontier populations, and
//! inventory table construction.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
