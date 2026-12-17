//! Cross-file `PlanInputs`, `Resources`, `RenderRows`, joined frontier populations, and
//! inventory table construction.

pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)] mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
