//! Scoped-thread LPT work-stealing adapter exposing only its crate-visible factory.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod connection;
mod constants;
pub(crate) mod factory;
mod settings;
mod types;
