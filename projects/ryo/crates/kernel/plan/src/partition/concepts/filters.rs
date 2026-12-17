//! Crossing column projection and literal-key filter extraction across cross-file readers.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
