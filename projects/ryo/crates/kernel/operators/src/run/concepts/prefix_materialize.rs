//! Lazy on-demand materialization of prefix-matched tree positions into `S::Table`.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
