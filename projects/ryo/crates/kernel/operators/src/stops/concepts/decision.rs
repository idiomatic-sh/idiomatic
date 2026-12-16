//! Decide stops while borrowing the current file.
pub mod factory;
mod interface;
pub(in crate::stops) mod service;
#[cfg(test)]
mod service_test;
