//! Outbound `LanguagePort` contract and its linked adapter.

pub mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
