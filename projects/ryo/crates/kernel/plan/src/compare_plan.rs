//! Parameter binding, Stage-1 summary extraction, Stage-2 comparison plans, and query validation.

pub mod concepts;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
