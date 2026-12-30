//! Public structural pattern lowering contract composing `pattern_plan`'s internal lowerer.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
