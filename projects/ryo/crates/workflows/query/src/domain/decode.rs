//! Pure decoding of engine answer tables into emitted rows, unknowns, skips, and tabular
//! `rows` projections.

pub mod concepts;
pub mod constants;
pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
