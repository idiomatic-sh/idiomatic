//! Pure decoding of engine answer tables into emitted rows, unknowns, skips, and tabular
//! `rows` projections.

pub(crate) mod concepts;
pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
