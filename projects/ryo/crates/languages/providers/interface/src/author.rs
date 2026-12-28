//! Language author library, shared value types, and domain concepts.

pub mod concepts;
pub mod errors;
#[cfg(test)]
mod errors_test;
mod service;
pub mod types;
#[cfg(test)]
mod types_test;
