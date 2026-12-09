//! Bounded-history `CHECK_SESSION live` line formatter adapter for the `session_report` port.

pub(crate) mod adapter;
pub(crate) mod connection;
pub(super) mod constants;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
