//! Project a previously indexed closure directly into a borrowed worker output.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
