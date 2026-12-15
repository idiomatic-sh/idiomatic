//! Single-element byte-slice resolution and condition evaluation for syntax prefix matchers.
pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
