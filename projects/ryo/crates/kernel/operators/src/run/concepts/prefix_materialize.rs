//! Lazy on-demand materialization of prefix-matched tree positions into `S::Table`.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
