//! Nine-step query execution pipeline coordinating inventory, kept-run lookup/publish, admission,
//! routing, worker scanning, cross-file evaluation, decoding, session reporting, and bounded
//! in-session caching.

pub(crate) mod concepts;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
