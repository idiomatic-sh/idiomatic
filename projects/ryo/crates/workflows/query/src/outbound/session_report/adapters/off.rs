//! No-op `session_report` adapter that drops every round tally.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
