//! Single-element byte-slice resolution and condition evaluation for syntax prefix matchers.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
