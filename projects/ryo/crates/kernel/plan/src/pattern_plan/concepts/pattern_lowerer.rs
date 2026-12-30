//! Structural pattern lowering, expansion, key inference, and static profiling sub-concept.

mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
