//! Bounded-history `CHECK_SESSION live` line formatter adapter for the `session_report` port.

mod adapter;
mod connection;
mod constants;
pub(crate) mod factory;
mod types;

#[cfg(test)]
mod adapter_test;
