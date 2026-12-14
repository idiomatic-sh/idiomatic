//! Classifying file paths against declared project manifest names.

pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
