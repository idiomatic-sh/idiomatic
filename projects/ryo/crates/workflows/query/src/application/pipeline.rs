//! Nine-step query execution pipeline coordinating inventory, kept-run lookup/publish, admission,
//! routing, worker scanning, cross-file evaluation, decoding, session reporting, and bounded
//! in-session caching.

pub mod constants;
pub mod errors;
pub(crate) mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
pub(crate) mod service_test;
