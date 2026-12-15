//! Read dictionary entries by spelling or by ID.

pub(crate) mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;

#[cfg(test)]
mod types_test;
