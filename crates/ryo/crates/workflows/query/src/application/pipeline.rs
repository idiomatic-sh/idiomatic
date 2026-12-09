//! Nine-step query execution pipeline coordinating inventory, kept-run lookup/publish, admission,
//! routing, worker scanning, cross-file evaluation, decoding, session reporting, and bounded
//! in-session caching.

pub mod constants;
pub mod errors;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
