//! Reading a file's element table, its children, and recorded diagnostics.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
