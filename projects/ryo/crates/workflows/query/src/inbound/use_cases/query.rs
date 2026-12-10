//! The `query` use case: executes a batch of query requests over repository corpora.

pub mod constants;
pub mod errors;
pub mod interface;
pub mod types;
pub mod use_case;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod use_case_test;
