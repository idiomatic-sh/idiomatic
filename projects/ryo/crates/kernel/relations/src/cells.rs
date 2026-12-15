//! Typed values and stored words.

mod constants;
pub(crate) mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
pub(crate) mod service_test;

#[cfg(test)]
mod types_test;
