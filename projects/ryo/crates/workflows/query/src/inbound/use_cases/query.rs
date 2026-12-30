//! Batch and multi-file structural query execution use case.

pub(crate) mod constants;
pub mod errors;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod interface;
pub mod types;
mod use_case;
#[cfg(test)]
mod use_case_test;
