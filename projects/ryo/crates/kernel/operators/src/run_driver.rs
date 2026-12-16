//! Resolve node dependencies in the active execution.
/// Recursive producer execution on a borrowed frame.
pub mod concepts;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
