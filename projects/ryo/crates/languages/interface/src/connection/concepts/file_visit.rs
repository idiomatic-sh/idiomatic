//! The typed, borrowed file passed to a walk visitor.

pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
