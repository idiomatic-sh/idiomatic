//! Tracing event adapter for the `session_report` port emitting `ryo::node_counters`.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
