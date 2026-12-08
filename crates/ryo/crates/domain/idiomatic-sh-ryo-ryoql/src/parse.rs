//! Batch admission of a catalog and its ordered rule texts.
mod constants;
mod errors;
pub mod interface;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
