//! Expanded operator steps and reader adjacency.

pub mod concepts;
/// Operator and argument spelling constants shared across expansion and typing.
pub(crate) mod constants;
pub mod factory;
/// Expansion interface.
pub mod interface;
/// Public read and rewrite operations over [`types::Steps`].
mod service;
#[cfg(test)]
mod service_test;
/// Public [`types::Steps`] container.
pub mod types;
#[cfg(test)]
mod types_test;
