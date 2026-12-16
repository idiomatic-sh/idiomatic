//! Resolve a file or dictionary entry and intern its selected captures.
pub mod factory;
pub mod interface;
#[cfg(test)]
mod interface_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
