//! The `rows` use case: executes queries over a repository root under a resident-memory budget
//! and projects a finished tabular report.

pub mod constants;
pub mod errors;
pub(crate) mod factory;
pub mod interface;
mod service;
pub mod types;
mod use_case;

#[cfg(test)]
mod use_case_test;
