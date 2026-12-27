//! Parameter binding, Stage-1 summary extraction, Stage-2 comparison plans, and query validation.

pub mod errors;
mod extract;
pub mod factory;
pub mod interface;
mod lower;
pub mod service;
#[cfg(test)]
mod service_test;
mod substitute;
pub mod types;
