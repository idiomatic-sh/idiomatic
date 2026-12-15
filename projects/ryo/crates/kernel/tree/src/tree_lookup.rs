//! Resolve indexed and textual queries against borrowed file columns.
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
