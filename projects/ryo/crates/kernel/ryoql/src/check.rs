//! Link and check input declarations, then report program summary and origins.
pub(crate) mod constants;
pub mod errors;
pub mod interface;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
